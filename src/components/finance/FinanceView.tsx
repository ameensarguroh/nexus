import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  AlertTriangle,
  ArrowDownLeft,
  ArrowUpRight,
  Landmark,
  Plus,
  RefreshCw,
  Sparkles,
  Trash2,
  TrendingDown,
  TrendingUp,
  Wallet,
} from 'lucide-react';
import { getErrorMessage, nexusApi } from '../../services/api';
import type {
  BillsDashboard,
  FinanceOverview,
  FinanceTransaction,
} from '../../types/models';
import { BillsRecurringTab } from './BillsRecurringTab';

interface FinanceViewProps {
  onAskAi: (prompt: string) => void;
  onNotify: (msg: string) => void;
  refreshKey?: number;
}

type FinanceTab = 'overview' | 'bills' | 'transactions' | 'loans' | 'budgets';

const CFO_QUICK_PROMPTS = [
  'How much money do I currently have?',
  'Which bills are unpaid this month?',
  'Is my rent paid this month?',
  'How much do I spend on recurring expenses?',
  'Convert my total expenses into INR',
];

function fmtMoney(currency: string, amount: number): string {
  const abs = Math.abs(amount);
  const formatted = abs.toLocaleString(undefined, {
    minimumFractionDigits: abs % 1 === 0 ? 0 : 2,
    maximumFractionDigits: 2,
  });
  return `${amount < 0 ? '-' : ''}${currency === 'INR' ? '₹' : `${currency} `}${formatted}`;
}

function fmtConverted(currency: string, amount: number, rate: number | null): string | null {
  if (!rate || rate <= 0) return null;
  if (currency === 'AED') {
    return `≈ ₹${(amount * rate).toLocaleString(undefined, { maximumFractionDigits: 0 })}`;
  }
  if (currency === 'INR') {
    return `≈ AED ${(amount / rate).toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
  }
  return null;
}

export function FinanceView({ onAskAi, onNotify, refreshKey }: FinanceViewProps) {
  const [overview, setOverview] = useState<FinanceOverview | null>(null);
  const [billsDash, setBillsDash] = useState<BillsDashboard | null>(null);
  const [transactions, setTransactions] = useState<FinanceTransaction[]>([]);
  const [loading, setLoading] = useState(true);
  const [refreshingFx, setRefreshingFx] = useState(false);
  const [tab, setTab] = useState<FinanceTab>('overview');
  const [selectedCurrency, setSelectedCurrency] = useState<string>('AED');
  const [error, setError] = useState<string | null>(null);

  // Quick-add modal states
  const [modal, setModal] = useState<
    null | 'account' | 'transaction' | 'loan' | 'repay' | 'budget'
  >(null);
  const [busy, setBusy] = useState(false);

  // Account form
  const [accName, setAccName] = useState('');
  const [accType, setAccType] = useState('bank');
  const [accCurrency, setAccCurrency] = useState('AED');
  const [accBalance, setAccBalance] = useState('');
  const [accEntity, setAccEntity] = useState('Personal');

  // Transaction form
  const [txType, setTxType] = useState<'expense' | 'income' | 'expected_income'>('expense');
  const [txStatus, setTxStatus] = useState<'completed' | 'pending' | 'expected'>('completed');
  const [txAmount, setTxAmount] = useState('');
  const [txCurrency, setTxCurrency] = useState('AED');
  const [txDesc, setTxDesc] = useState('');
  const [txCategory, setTxCategory] = useState('');
  const [txEntity, setTxEntity] = useState('Personal');
  const [txDate, setTxDate] = useState(() => new Date().toISOString().slice(0, 10));
  const [txAccountId, setTxAccountId] = useState('');
  const [txRecurring, setTxRecurring] = useState(false);

  // Loan form
  const [loanDir, setLoanDir] = useState<'owed_by_me' | 'owed_to_me'>('owed_by_me');
  const [loanParty, setLoanParty] = useState('');
  const [loanAmount, setLoanAmount] = useState('');
  const [loanCurrency, setLoanCurrency] = useState('AED');
  const [loanDueDate, setLoanDueDate] = useState('');
  const [loanEntity, setLoanEntity] = useState('Personal');
  const [loanNotes, setLoanNotes] = useState('');

  // Repay form
  const [repayLoanId, setRepayLoanId] = useState('');
  const [repayAmount, setRepayAmount] = useState('');
  const [repayAccountId, setRepayAccountId] = useState('');

  // Budget form
  const [budgetCategory, setBudgetCategory] = useState('Food');
  const [budgetCurrency, setBudgetCurrency] = useState('AED');
  const [budgetLimit, setBudgetLimit] = useState('');
  const [budgetEntity, setBudgetEntity] = useState('Personal');

  const loadData = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [ov, txs, bills] = await Promise.all([
        nexusApi.getFinanceOverview(),
        nexusApi.listFinanceTransactions(150),
        nexusApi.getBillsDashboard(),
      ]);
      setOverview(ov);
      setTransactions(txs);
      setBillsDash(bills);
      if (ov.currencies.length > 0) {
        setSelectedCurrency((prev) =>
          ov.currencies.some((c) => c.currency === prev)
            ? prev
            : ov.currencies[0].currency
        );
      }
    } catch (err) {
      setError(getErrorMessage(err));
    } finally {
      setLoading(false);
    }
  }, []);

  const handleRefreshFx = useCallback(async (manual = false) => {
    setRefreshingFx(true);
    try {
      const info = await nexusApi.refreshFxRate();
      const bills = await nexusApi.getBillsDashboard();
      setBillsDash(bills);
      if (manual) {
        if (info.status === 'live' && info.rate) {
          onNotify(`Live rate updated: 1 AED = ₹${info.rate.toFixed(2)}`);
        } else if (info.error) {
          onNotify(info.error);
        }
      }
    } catch (err) {
      if (manual) onNotify(getErrorMessage(err));
    } finally {
      setRefreshingFx(false);
    }
  }, [onNotify]);

  useEffect(() => {
    void loadData();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [refreshKey]);

  useEffect(() => {
    // Silent auto-refresh on mount and every 30 minutes (no repeated toast spam!)
    void handleRefreshFx(false);
    const timer = window.setInterval(() => void handleRefreshFx(false), 30 * 60_000);
    return () => window.clearInterval(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const fxRate = billsDash?.exchangeRate.rate ?? null;

  const activeCurrSummary = useMemo(() => {
    if (!overview) return null;
    return (
      overview.currencies.find((c) => c.currency === selectedCurrency) ??
      overview.currencies[0] ??
      null
    );
  }, [overview, selectedCurrency]);

  const currencyList = useMemo(() => {
    if (!overview || overview.currencies.length === 0) return ['AED'];
    return overview.currencies.map((c) => c.currency);
  }, [overview]);

  const categorySpendFiltered = useMemo(() => {
    if (!overview) return [];
    return overview.spendingByCategory.filter((c) => c.currency === selectedCurrency);
  }, [overview, selectedCurrency]);

  const maxCategorySpend = Math.max(
    1,
    ...categorySpendFiltered.map((c) => c.amount)
  );

  const handleAddAccount = async () => {
    if (!accName.trim()) return;
    setBusy(true);
    try {
      await nexusApi.createFinanceAccount({
        name: accName.trim(),
        accountType: accType,
        currency: accCurrency,
        balance: Number(accBalance || 0),
        entity: accEntity.trim() || 'Personal',
      });
      setModal(null);
      setAccName('');
      setAccBalance('');
      onNotify('Account added.');
      await loadData();
    } catch (err) {
      setError(getErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleAddTransaction = async () => {
    const amount = Number(txAmount);
    if (!txDesc.trim() || !amount || amount <= 0) return;
    setBusy(true);
    try {
      await nexusApi.createFinanceTransaction({
        accountId: txAccountId || null,
        txType,
        amount,
        currency: txCurrency,
        category: txCategory.trim() || undefined,
        description: txDesc.trim(),
        entity: txEntity.trim() || 'Personal',
        txDate,
        status: txType === 'expected_income' ? 'expected' : txStatus,
        isRecurring: txRecurring,
        recurringInterval: txRecurring ? 'monthly' : undefined,
      });
      setModal(null);
      setTxAmount('');
      setTxDesc('');
      setTxCategory('');
      setTxRecurring(false);
      onNotify('Transaction recorded.');
      await loadData();
    } catch (err) {
      setError(getErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleAddLoan = async () => {
    const amt = Number(loanAmount);
    if (!loanParty.trim() || !amt || amt <= 0) return;
    setBusy(true);
    try {
      await nexusApi.createFinanceLoan({
        direction: loanDir,
        counterparty: loanParty.trim(),
        principalAmount: amt,
        currency: loanCurrency,
        dueDate: loanDueDate || undefined,
        entity: loanEntity.trim() || 'Personal',
        notes: loanNotes.trim() || undefined,
      });
      setModal(null);
      setLoanParty('');
      setLoanAmount('');
      setLoanDueDate('');
      setLoanNotes('');
      onNotify('Loan record created.');
      await loadData();
    } catch (err) {
      setError(getErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleRepayLoan = async () => {
    const amt = Number(repayAmount);
    if (!repayLoanId || !amt || amt <= 0) return;
    setBusy(true);
    try {
      await nexusApi.recordFinanceLoanRepayment({
        loanId: repayLoanId,
        amount: amt,
        accountId: repayAccountId || null,
      });
      setModal(null);
      setRepayAmount('');
      onNotify('Repayment recorded.');
      await loadData();
    } catch (err) {
      setError(getErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleSaveBudget = async () => {
    const lim = Number(budgetLimit);
    if (!budgetCategory.trim() || !lim || lim <= 0) return;
    setBusy(true);
    try {
      await nexusApi.upsertFinanceBudget({
        category: budgetCategory.trim(),
        currency: budgetCurrency,
        monthlyLimit: lim,
        entity: budgetEntity.trim() || 'Personal',
      });
      setModal(null);
      setBudgetLimit('');
      onNotify('Budget saved.');
      await loadData();
    } catch (err) {
      setError(getErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-[10px]">
      <section
        className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-[25px]"
        style={{
          background: 'var(--bg-card)',
          border: 'var(--border-card)',
          backdropFilter: 'blur(var(--blur-card))',
          WebkitBackdropFilter: 'blur(var(--blur-card))',
        }}
      >
        {/* Header */}
        <div
          className="flex h-[54px] shrink-0 flex-wrap items-center justify-between gap-2 px-5"
          style={{ background: 'var(--bg-card-header)' }}
        >
          <div className="flex items-center gap-2.5">
            <Wallet className="h-4.5 w-4.5 text-[#A9BCE1]" />
            <h1 className="text-[16px] font-semibold text-white">
              Finance &amp; Personal CFO
            </h1>
            <div className="ml-2 flex items-center gap-1 rounded-full border border-white/12 bg-white/[0.05] p-0.5 text-[11px]">
              {currencyList.map((c) => (
                <button
                  key={c}
                  type="button"
                  onClick={() => setSelectedCurrency(c)}
                  className={`cursor-pointer rounded-full px-2.5 py-0.5 font-medium transition ${
                    selectedCurrency === c
                      ? 'bg-[#A9BCE1]/25 text-white'
                      : 'text-white/55 hover:text-white'
                  }`}
                >
                  {c}
                </button>
              ))}
            </div>
          </div>

          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => setModal('account')}
              className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-white/15 bg-white/[0.07] px-3 py-1 text-[11.5px] font-medium text-white hover:bg-white/[0.14]"
            >
              <Plus className="h-3.5 w-3.5" /> Account
            </button>
            <button
              type="button"
              onClick={() => setModal('transaction')}
              className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[#A9BCE1]/40 bg-[#A9BCE1]/20 px-3 py-1 text-[11.5px] font-medium text-white hover:bg-[#A9BCE1]/30"
            >
              <Plus className="h-3.5 w-3.5" /> Entry
            </button>
            <button
              type="button"
              onClick={() => setModal('loan')}
              className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-white/15 bg-white/[0.07] px-3 py-1 text-[11.5px] font-medium text-white hover:bg-white/[0.14]"
            >
              <Plus className="h-3.5 w-3.5" /> Loan
            </button>
            <button
              type="button"
              onClick={() => void loadData()}
              className="cursor-pointer rounded-full border border-white/12 bg-white/[0.06] p-1.5 text-white/70 hover:bg-white/15 hover:text-white"
              title="Refresh financial data"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${loading ? 'animate-spin' : ''}`} />
            </button>
          </div>
        </div>

        {/* Navigation Sub-tabs */}
        <div className="flex shrink-0 items-center justify-between border-b border-white/10 px-5 py-2">
          <div className="flex items-center gap-1.5">
            {(
              [
                ['overview', 'Overview & Insights'],
                ['bills', 'Bills & Recurring'],
                ['transactions', 'Transactions'],
                ['loans', 'Loans & Debts'],
                ['budgets', 'Budgets & Alerts'],
              ] as const
            ).map(([k, label]) => (
              <button
                key={k}
                type="button"
                onClick={() => setTab(k)}
                className={`cursor-pointer rounded-full px-3 py-1 text-[12px] font-medium transition ${
                  tab === k
                    ? 'border border-white/25 bg-white/12 text-white'
                    : 'border border-transparent text-white/55 hover:text-white'
                }`}
              >
                {label}
              </button>
            ))}
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => void handleRefreshFx(true)}
              title={
                billsDash?.exchangeRate.fetchedAt
                  ? `Last updated: ${new Date(billsDash.exchangeRate.fetchedAt).toLocaleString()} • Click to refresh`
                  : 'Refresh live AED/INR exchange rate'
              }
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-white/15 bg-white/[0.06] px-2.5 py-0.5 text-[11px] font-medium text-white/85 hover:bg-white/[0.12]"
            >
              <span
                className={`h-1.5 w-1.5 rounded-full ${
                  billsDash?.exchangeRate.status === 'live'
                    ? 'bg-emerald-400'
                    : billsDash?.exchangeRate.status === 'cached'
                    ? 'bg-amber-400'
                    : 'bg-rose-400'
                }`}
              />
              {fxRate ? `1 AED = ₹${fxRate.toFixed(2)}` : 'FX Rate N/A'}
              <RefreshCw className={`h-2.5 w-2.5 ${refreshingFx ? 'animate-spin' : ''}`} />
            </button>
            {overview && overview.alerts.length > 0 && (
              <span className="inline-flex items-center gap-1 rounded-full border border-amber-400/35 bg-amber-400/15 px-2.5 py-0.5 text-[11px] font-medium text-amber-200">
                <AlertTriangle className="h-3 w-3" />
                {overview.alerts.length} alert{overview.alerts.length === 1 ? '' : 's'}
              </span>
            )}
          </div>
        </div>

        {/* Scrollable Content */}
        <div className="nexus-scroll flex-1 space-y-4 overflow-y-auto p-5">
          {error && (
            <div className="rounded-[12px] border border-rose-400/30 bg-rose-400/10 px-3 py-2 text-[12px] text-rose-200">
              {error}
            </div>
          )}

          {/* Daily Financial Briefing Banner */}
          {overview && (
            <div
              className={`rounded-[18px] border p-4 ${
                overview.briefing.hasShortage
                  ? 'border-rose-400/35 bg-rose-400/[0.08]'
                  : 'border-[#A9BCE1]/25 bg-[#A9BCE1]/[0.07]'
              }`}
            >
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div className="space-y-1">
                  <div className="flex items-center gap-2 text-[12px] font-semibold text-[#A9BCE1]">
                    <Sparkles className="h-3.5 w-3.5" />
                    <span>Daily Financial Briefing</span>
                  </div>
                  <p className="text-[14px] font-semibold text-white">
                    {overview.briefing.greetingLine}
                  </p>
                  {overview.briefing.summaryLines.map((line) => (
                    <p key={line} className="text-[12.5px] text-white/80">
                      {line}
                    </p>
                  ))}
                  {overview.briefing.upcomingObligations.length > 0 && (
                    <ul className="mt-1 list-disc space-y-0.5 pl-4 text-[12px] text-white/75">
                      {overview.briefing.upcomingObligations.map((ob) => (
                        <li key={ob}>{ob}</li>
                      ))}
                    </ul>
                  )}
                  <p className="pt-1 text-[12px] text-white/85">
                    {overview.briefing.statusMessage}{' '}
                    <span className="font-semibold text-white">
                      {overview.briefing.priorityAction}
                    </span>
                  </p>
                </div>
              </div>

              {/* Ask Nexus CFO Quick Chips */}
              <div className="mt-3 flex flex-wrap gap-1.5 border-t border-white/10 pt-3">
                {CFO_QUICK_PROMPTS.map((q) => (
                  <button
                    key={q}
                    type="button"
                    onClick={() => onAskAi(q)}
                    className="cursor-pointer rounded-full border border-white/15 bg-black/25 px-2.5 py-1 text-[11px] text-white/80 transition hover:border-[#A9BCE1]/45 hover:bg-[#A9BCE1]/15 hover:text-white"
                  >
                    Ask: {q}
                  </button>
                ))}
              </div>
            </div>
          )}

          {/* BILLS & RECURRING TAB */}
          {tab === 'bills' && billsDash && (
            <BillsRecurringTab
              dashboard={billsDash}
              accounts={overview?.accounts ?? []}
              fxRate={fxRate}
              onRefresh={loadData}
              onNotify={onNotify}
            />
          )}

          {/* OVERVIEW TAB */}
          {tab === 'overview' && (
            <div className="space-y-4">
              {/* KPI Grid with Dual Currency */}
              <div className="grid grid-cols-2 gap-3 lg:grid-cols-3">
                <KpiCard
                  label={`Available Balance (${selectedCurrency})`}
                  value={fmtMoney(selectedCurrency, activeCurrSummary?.availableBalance ?? 0)}
                  converted={fmtConverted(selectedCurrency, activeCurrSummary?.availableBalance ?? 0, fxRate)}
                  sub="Actual recorded funds only"
                  icon={<Landmark className="h-4 w-4 text-[#A9BCE1]" />}
                />
                <KpiCard
                  label="Monthly Income (Actual)"
                  value={fmtMoney(selectedCurrency, activeCurrSummary?.monthlyIncome ?? 0)}
                  converted={fmtConverted(selectedCurrency, activeCurrSummary?.monthlyIncome ?? 0, fxRate)}
                  sub={`Expected (not received): ${fmtMoney(
                    selectedCurrency,
                    activeCurrSummary?.expectedIncome ?? 0
                  )}`}
                  icon={<TrendingUp className="h-4 w-4 text-emerald-300" />}
                />
                <KpiCard
                  label="Monthly Expenses"
                  value={fmtMoney(selectedCurrency, activeCurrSummary?.monthlyExpenses ?? 0)}
                  converted={fmtConverted(selectedCurrency, activeCurrSummary?.monthlyExpenses ?? 0, fxRate)}
                  sub="Completed spending this month"
                  icon={<TrendingDown className="h-4 w-4 text-rose-300" />}
                />
                <KpiCard
                  label="Outstanding Debt (Owed by Me)"
                  value={fmtMoney(selectedCurrency, activeCurrSummary?.outstandingDebt ?? 0)}
                  converted={fmtConverted(selectedCurrency, activeCurrSummary?.outstandingDebt ?? 0, fxRate)}
                  sub={`Owed to me: ${fmtMoney(
                    selectedCurrency,
                    activeCurrSummary?.receivableLoans ?? 0
                  )}`}
                  icon={<ArrowUpRight className="h-4 w-4 text-amber-300" />}
                />
                <KpiCard
                  label="Upcoming Obligations (30d)"
                  value={fmtMoney(selectedCurrency, activeCurrSummary?.upcomingObligations ?? 0)}
                  converted={fmtConverted(selectedCurrency, activeCurrSummary?.upcomingObligations ?? 0, fxRate)}
                  sub="Pending bills + due loans"
                  icon={<ArrowDownLeft className="h-4 w-4 text-[#A9BCE1]" />}
                />
                <KpiCard
                  label="Projected EOM (Actual)"
                  value={fmtMoney(selectedCurrency, activeCurrSummary?.projectedEomActual ?? 0)}
                  converted={fmtConverted(selectedCurrency, activeCurrSummary?.projectedEomActual ?? 0, fxRate)}
                  sub={`Status: ${(activeCurrSummary?.cashFlowStatus ?? 'no_data').toUpperCase()}`}
                  accent={
                    (activeCurrSummary?.shortageAmount ?? 0) > 0 ? 'danger' : 'normal'
                  }
                  icon={<Wallet className="h-4 w-4 text-[#A9BCE1]" />}
                />
              </div>

              {/* Bills & Recurring Quick Summary Strip */}
              {billsDash && (
                <div className="grid grid-cols-2 gap-2.5 lg:grid-cols-4">
                  <button
                    type="button"
                    onClick={() => setTab('bills')}
                    className="cursor-pointer rounded-[14px] border border-sky-400/25 bg-sky-500/10 p-3 text-left hover:brightness-110"
                  >
                    <p className="text-[10.5px] text-sky-200/80">Next Payment Due</p>
                    <p className="mt-0.5 truncate text-[13px] font-semibold text-white">
                      {billsDash.nextPaymentDue
                        ? `${billsDash.nextPaymentDue.name} (${billsDash.nextPaymentDue.dueDate})`
                        : 'No upcoming bills'}
                    </p>
                  </button>
                  <button
                    type="button"
                    onClick={() => setTab('bills')}
                    className="cursor-pointer rounded-[14px] border border-emerald-400/25 bg-emerald-500/10 p-3 text-left hover:brightness-110"
                  >
                    <p className="text-[10.5px] text-emerald-200/80">Paid This Month</p>
                    <p className="mt-0.5 text-[13px] font-semibold text-white tabular-nums">
                      {fmtMoney('AED', billsDash.paidThisMonthAed)}
                      {billsDash.paidThisMonthInr > 0 ? ` • ₹${billsDash.paidThisMonthInr}` : ''}
                    </p>
                  </button>
                  <button
                    type="button"
                    onClick={() => setTab('bills')}
                    className="cursor-pointer rounded-[14px] border border-rose-400/25 bg-rose-500/10 p-3 text-left hover:brightness-110"
                  >
                    <p className="text-[10.5px] text-rose-200/80">Overdue Bills</p>
                    <p className="mt-0.5 text-[13px] font-semibold text-white tabular-nums">
                      {billsDash.overdueCount}
                    </p>
                  </button>
                  <button
                    type="button"
                    onClick={() => setTab('bills')}
                    className="cursor-pointer rounded-[14px] border border-[#A9BCE1]/25 bg-[#A9BCE1]/10 p-3 text-left hover:brightness-110"
                  >
                    <p className="text-[10.5px] text-[#A9BCE1]">Monthly Recurring</p>
                    <p className="mt-0.5 text-[13px] font-semibold text-white tabular-nums">
                      {fmtMoney('AED', billsDash.monthlyRecurringAed)}
                      {billsDash.monthlyRecurringInr > 0 ? ` • ₹${billsDash.monthlyRecurringInr}` : ''}
                    </p>
                  </button>
                </div>
              )}

              {/* Spending Categories & Entities */}
              <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
                <div className="rounded-[18px] border border-white/12 bg-black/20 p-4">
                  <h3 className="text-[13px] font-semibold text-white">
                    Spending by Category ({selectedCurrency})
                  </h3>
                  {categorySpendFiltered.length === 0 ? (
                    <p className="mt-3 text-[12px] text-white/45">
                      No completed expenses recorded this month yet.
                    </p>
                  ) : (
                    <div className="mt-3 space-y-2.5">
                      {categorySpendFiltered.map((item) => (
                        <div key={`${item.currency}-${item.category}`}>
                          <div className="flex justify-between text-[12px]">
                            <span className="text-white/85">{item.category}</span>
                            <span className="font-medium tabular-nums text-white">
                              {fmtMoney(item.currency, item.amount)}
                            </span>
                          </div>
                          <div className="mt-1 h-1.5 w-full overflow-hidden rounded-full bg-white/10">
                            <div
                              className="h-full rounded-full bg-[#A9BCE1]"
                              style={{
                                width: `${Math.max(
                                  6,
                                  Math.round((item.amount / maxCategorySpend) * 100)
                                )}%`,
                              }}
                            />
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                <div className="rounded-[18px] border border-white/12 bg-black/20 p-4">
                  <h3 className="text-[13px] font-semibold text-white">
                    Earnings by Entity (Personal / Businesses)
                  </h3>
                  {!overview || overview.entitySummaries.length === 0 ? (
                    <p className="mt-3 text-[12px] text-white/45">
                      Tag transactions with an entity (e.g. Personal, Business name) to track net earnings separately.
                    </p>
                  ) : (
                    <div className="mt-3 space-y-2">
                      {overview.entitySummaries.map((ent) => (
                        <div
                          key={`${ent.entity}-${ent.currency}`}
                          className="flex items-center justify-between rounded-[12px] border border-white/8 bg-white/[0.04] px-3 py-2 text-[12px]"
                        >
                          <div>
                            <p className="font-semibold text-white">{ent.entity}</p>
                            <p className="text-[10.5px] text-white/50">
                              In {fmtMoney(ent.currency, ent.income)} • Out{' '}
                              {fmtMoney(ent.currency, ent.expenses)}
                              {ent.expectedIncome > 0
                                ? ` • Expected ${fmtMoney(ent.currency, ent.expectedIncome)}`
                                : ''}
                            </p>
                          </div>
                          <span
                            className={`font-semibold tabular-nums ${
                              ent.net >= 0 ? 'text-emerald-300' : 'text-rose-300'
                            }`}
                          >
                            {fmtMoney(ent.currency, ent.net)}
                          </span>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>

              {/* Accounts List */}
              <div className="rounded-[18px] border border-white/12 bg-black/20 p-4">
                <h3 className="text-[13px] font-semibold text-white">Accounts</h3>
                {!overview || overview.accounts.length === 0 ? (
                  <p className="mt-2 text-[12px] text-white/45">
                    No accounts added yet. Click &ldquo;+ Account&rdquo; above to add your bank, cash, or business wallet.
                  </p>
                ) : (
                  <div className="mt-3 grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3">
                    {overview.accounts.map((acc) => (
                      <div
                        key={acc.id}
                        className="flex items-center justify-between rounded-[12px] border border-white/10 bg-white/[0.04] px-3 py-2.5"
                      >
                        <div className="min-w-0">
                          <p className="truncate text-[13px] font-semibold text-white">
                            {acc.name}
                          </p>
                          <p className="text-[11px] text-white/50">
                            {acc.entity} • {acc.accountType}
                          </p>
                        </div>
                        <div className="flex items-center gap-2">
                          <span className="text-[13px] font-semibold tabular-nums text-white">
                            {fmtMoney(acc.currency, acc.balance)}
                          </span>
                          <button
                            type="button"
                            onClick={async () => {
                              await nexusApi.deleteFinanceAccount(acc.id);
                              await loadData();
                            }}
                            className="cursor-pointer rounded p-1 text-white/35 hover:bg-rose-400/15 hover:text-rose-300"
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          )}

          {/* TRANSACTIONS TAB */}
          {tab === 'transactions' && (
            <div className="rounded-[18px] border border-white/12 bg-black/20 p-4">
              {transactions.length === 0 ? (
                <p className="py-6 text-center text-[12.5px] text-white/50">
                  No transactions recorded yet. Click &ldquo;+ Entry&rdquo; to add income, expense, upcoming bill, or expected income.
                </p>
              ) : (
                <div className="space-y-1.5">
                  {transactions.map((t) => (
                    <div
                      key={t.id}
                      className="flex flex-wrap items-center justify-between gap-2 rounded-[12px] border border-white/8 bg-white/[0.03] px-3 py-2 text-[12px]"
                    >
                      <div className="min-w-0 flex-1">
                        <p className="truncate font-medium text-white">{t.description}</p>
                        <p className="text-[10.5px] text-white/50">
                          {t.txDate} • {t.category} • {t.entity}
                          {t.isRecurring ? ' • Recurring' : ''} •{' '}
                          <span className="capitalize">{t.status}</span>
                        </p>
                      </div>
                      <div className="flex items-center gap-2">
                        <span
                          className={`rounded-full border px-2 py-0.5 text-[10px] ${
                            t.txType === 'expected_income'
                              ? 'border-sky-400/30 bg-sky-400/10 text-sky-200'
                              : t.txType === 'income'
                              ? 'border-emerald-400/30 bg-emerald-400/10 text-emerald-200'
                              : 'border-rose-400/30 bg-rose-400/10 text-rose-200'
                          }`}
                        >
                          {t.txType === 'expected_income' ? 'expected' : t.txType}
                        </span>
                        <span className="min-w-[88px] text-right font-semibold tabular-nums text-white">
                          {fmtMoney(t.currency, t.amount)}
                        </span>
                        <button
                          type="button"
                          onClick={async () => {
                            await nexusApi.deleteFinanceTransaction(t.id);
                            await loadData();
                          }}
                          className="cursor-pointer rounded p-1 text-white/35 hover:bg-rose-400/15 hover:text-rose-300"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}

          {/* LOANS TAB */}
          {tab === 'loans' && (
            <div className="rounded-[18px] border border-white/12 bg-black/20 p-4">
              {!overview || overview.loans.length === 0 ? (
                <p className="py-6 text-center text-[12.5px] text-white/50">
                  No loan records yet. Click &ldquo;+ Loan&rdquo; to track money owed by you or owed to you.
                </p>
              ) : (
                <div className="space-y-2">
                  {overview.loans.map((l) => (
                    <div
                      key={l.id}
                      className="flex flex-wrap items-center justify-between gap-2 rounded-[12px] border border-white/10 bg-white/[0.04] px-3.5 py-2.5 text-[12px]"
                    >
                      <div>
                        <p className="font-semibold text-white">
                          {l.counterparty}{' '}
                          <span className="ml-1 rounded bg-white/10 px-1.5 py-0.5 text-[10px] font-normal text-white/70">
                            {l.direction === 'owed_by_me' ? 'I owe' : 'Owed to me'}
                          </span>
                        </p>
                        <p className="text-[11px] text-white/50">
                          {l.entity} • Status: {l.status}
                          {l.dueDate ? ` • Due ${l.dueDate}` : ''}
                        </p>
                      </div>
                      <div className="flex items-center gap-2">
                        <span className="font-semibold tabular-nums text-white">
                          {fmtMoney(l.currency, l.remainingAmount)}{' '}
                          <span className="text-[10.5px] font-normal text-white/45">
                            / {fmtMoney(l.currency, l.principalAmount)}
                          </span>
                        </span>
                        {l.status !== 'paid' && (
                          <button
                            type="button"
                            onClick={() => {
                              setRepayLoanId(l.id);
                              setRepayAmount(String(l.remainingAmount));
                              setModal('repay');
                            }}
                            className="cursor-pointer rounded-full border border-emerald-400/35 bg-emerald-400/15 px-2.5 py-1 text-[11px] font-medium text-emerald-200 hover:bg-emerald-400/25"
                          >
                            Repay
                          </button>
                        )}
                        <button
                          type="button"
                          onClick={async () => {
                            await nexusApi.deleteFinanceLoan(l.id);
                            await loadData();
                          }}
                          className="cursor-pointer rounded p-1 text-white/35 hover:bg-rose-400/15 hover:text-rose-300"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}

          {/* BUDGETS & ALERTS TAB */}
          {tab === 'budgets' && (
            <div className="space-y-4">
              <div className="rounded-[18px] border border-white/12 bg-black/20 p-4">
                <div className="mb-3 flex items-center justify-between">
                  <h3 className="text-[13px] font-semibold text-white">Monthly Budgets</h3>
                  <button
                    type="button"
                    onClick={() => setModal('budget')}
                    className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[#A9BCE1]/40 bg-[#A9BCE1]/20 px-3 py-1 text-[11px] font-medium text-white hover:bg-[#A9BCE1]/30"
                  >
                    <Plus className="h-3 w-3" /> Set Budget
                  </button>
                </div>
                {!overview || overview.budgets.length === 0 ? (
                  <p className="text-[12px] text-white/45">No budgets configured yet.</p>
                ) : (
                  <div className="space-y-2.5">
                    {overview.budgets.map((b) => {
                      const pct = Math.min(
                        100,
                        Math.round((b.spentThisMonth / Math.max(1, b.monthlyLimit)) * 100)
                      );
                      const over = b.spentThisMonth > b.monthlyLimit;
                      return (
                        <div key={b.id}>
                          <div className="flex items-center justify-between text-[12px]">
                            <span className="text-white/85">
                              {b.category} ({b.entity})
                            </span>
                            <div className="flex items-center gap-2">
                              <span className={over ? 'font-semibold text-rose-300' : 'text-white'}>
                                {fmtMoney(b.currency, b.spentThisMonth)} /{' '}
                                {fmtMoney(b.currency, b.monthlyLimit)}
                              </span>
                              <button
                                type="button"
                                onClick={async () => {
                                  await nexusApi.deleteFinanceBudget(b.id);
                                  await loadData();
                                }}
                                className="cursor-pointer rounded p-1 text-white/35 hover:text-rose-300"
                              >
                                <Trash2 className="h-3 w-3" />
                              </button>
                            </div>
                          </div>
                          <div className="mt-1 h-1.5 w-full overflow-hidden rounded-full bg-white/10">
                            <div
                              className={`h-full rounded-full ${
                                over ? 'bg-rose-400' : 'bg-emerald-400'
                              }`}
                              style={{ width: `${pct}%` }}
                            />
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>

              <div className="rounded-[18px] border border-white/12 bg-black/20 p-4">
                <h3 className="mb-2 text-[13px] font-semibold text-white">
                  Smart Financial Alerts
                </h3>
                {!overview || overview.alerts.length === 0 ? (
                  <p className="text-[12px] text-white/45">
                    All clear — no shortages, overdue payments, or budget overruns.
                  </p>
                ) : (
                  <div className="space-y-2">
                    {overview.alerts.map((a) => (
                      <div
                        key={a.id}
                        className={`rounded-[12px] border px-3 py-2 text-[12px] ${
                          a.severity === 'critical'
                            ? 'border-rose-400/35 bg-rose-400/10 text-rose-100'
                            : a.severity === 'warning'
                            ? 'border-amber-400/35 bg-amber-400/10 text-amber-100'
                            : 'border-white/12 bg-white/[0.04] text-white/80'
                        }`}
                      >
                        <p className="font-semibold">{a.title}</p>
                        <p className="text-[11px] opacity-80">{a.detail}</p>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          )}
        </div>
      </section>

      {/* MODALS */}
      {modal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm">
          <div className="w-full max-w-[420px] rounded-[22px] border border-white/20 bg-[#151B26] p-5 shadow-2xl">
            <h3 className="text-[15px] font-semibold text-white">
              {modal === 'account' && 'Add Financial Account'}
              {modal === 'transaction' && 'Add Financial Entry'}
              {modal === 'loan' && 'Create Loan / Debt Record'}
              {modal === 'repay' && 'Record Loan Repayment'}
              {modal === 'budget' && 'Set Monthly Budget'}
            </h3>

            <div className="mt-3 space-y-2.5 text-[12.5px]">
              {modal === 'account' && (
                <>
                  <input value={accName} onChange={(e) => setAccName(e.target.value)} placeholder="Account name (e.g. Primary Bank)" className="w-full rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-white outline-none" />
                  <div className="grid grid-cols-2 gap-2">
                    <select value={accType} onChange={(e) => setAccType(e.target.value)} className="rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-2 text-white">
                      <option value="bank">Bank</option>
                      <option value="cash">Cash</option>
                      <option value="wallet">Wallet</option>
                      <option value="business">Business</option>
                    </select>
                    <select value={accCurrency} onChange={(e) => setAccCurrency(e.target.value)} className="rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-2 text-white">
                      <option value="AED">AED</option>
                      <option value="INR">INR</option>
                      <option value="USD">USD</option>
                    </select>
                  </div>
                  <input type="number" value={accBalance} onChange={(e) => setAccBalance(e.target.value)} placeholder="Current balance" className="w-full rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-white outline-none" />
                  <input value={accEntity} onChange={(e) => setAccEntity(e.target.value)} placeholder="Entity (e.g. Personal or Business name)" className="w-full rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-white outline-none" />
                </>
              )}

              {modal === 'transaction' && (
                <>
                  <div className="grid grid-cols-2 gap-2">
                    <select value={txType} onChange={(e) => setTxType(e.target.value as typeof txType)} className="rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-2 text-white">
                      <option value="expense">Expense</option>
                      <option value="income">Income (Received)</option>
                      <option value="expected_income">Expected Income</option>
                    </select>
                    {txType !== 'expected_income' ? (
                      <select value={txStatus} onChange={(e) => setTxStatus(e.target.value as typeof txStatus)} className="rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-2 text-white">
                        <option value="completed">Completed</option>
                        <option value="pending">Upcoming / Pending</option>
                      </select>
                    ) : (
                      <div className="flex items-center rounded-[10px] border border-white/10 bg-white/[0.04] px-2.5 text-[11px] text-sky-200">
                        Not counted as cash
                      </div>
                    )}
                  </div>
                  <input value={txDesc} onChange={(e) => setTxDesc(e.target.value)} placeholder="Description (e.g. January rent)" className="w-full rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-white outline-none" />
                  <div className="grid grid-cols-2 gap-2">
                    <input type="number" value={txAmount} onChange={(e) => setTxAmount(e.target.value)} placeholder="Amount" className="rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-white outline-none" />
                    <select value={txCurrency} onChange={(e) => setTxCurrency(e.target.value)} className="rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-2 text-white">
                      <option value="AED">AED</option>
                      <option value="INR">INR</option>
                      <option value="USD">USD</option>
                    </select>
                  </div>
                  <div className="grid grid-cols-2 gap-2">
                    <input value={txCategory} onChange={(e) => setTxCategory(e.target.value)} placeholder="Category (auto if blank)" className="rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-white outline-none" />
                    <input value={txEntity} onChange={(e) => setTxEntity(e.target.value)} placeholder="Entity (Personal / Business)" className="rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-white outline-none" />
                  </div>
                  <div className="grid grid-cols-2 gap-2">
                    <input type="date" value={txDate} onChange={(e) => setTxDate(e.target.value)} className="rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-2 text-white" />
                    <select value={txAccountId} onChange={(e) => setTxAccountId(e.target.value)} className="rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-2 text-white">
                      <option value="">No linked account</option>
                      {overview?.accounts.map((a) => (
                        <option key={a.id} value={a.id}>{a.name} ({a.currency})</option>
                      ))}
                    </select>
                  </div>
                  <label className="flex items-center gap-2 text-[11.5px] text-white/75">
                    <input type="checkbox" checked={txRecurring} onChange={(e) => setTxRecurring(e.target.checked)} />
                    Monthly recurring entry
                  </label>
                </>
              )}

              {modal === 'loan' && (
                <>
                  <select value={loanDir} onChange={(e) => setLoanDir(e.target.value as typeof loanDir)} className="w-full rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-2 text-white">
                    <option value="owed_by_me">I owe money (Debt)</option>
                    <option value="owed_to_me">Someone owes me (Receivable)</option>
                  </select>
                  <input value={loanParty} onChange={(e) => setLoanParty(e.target.value)} placeholder="Person / Lender name" className="w-full rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-white outline-none" />
                  <div className="grid grid-cols-2 gap-2">
                    <input type="number" value={loanAmount} onChange={(e) => setLoanAmount(e.target.value)} placeholder="Amount" className="rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-white outline-none" />
                    <select value={loanCurrency} onChange={(e) => setLoanCurrency(e.target.value)} className="rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-2 text-white">
                      <option value="AED">AED</option>
                      <option value="INR">INR</option>
                      <option value="USD">USD</option>
                    </select>
                  </div>
                  <input type="date" value={loanDueDate} onChange={(e) => setLoanDueDate(e.target.value)} className="w-full rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-2 text-white" />
                  <input value={loanEntity} onChange={(e) => setLoanEntity(e.target.value)} placeholder="Entity (Personal / Business)" className="w-full rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-white outline-none" />
                  <input value={loanNotes} onChange={(e) => setLoanNotes(e.target.value)} placeholder="Notes (optional)" className="w-full rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-white outline-none" />
                </>
              )}

              {modal === 'repay' && (
                <>
                  <input type="number" value={repayAmount} onChange={(e) => setRepayAmount(e.target.value)} placeholder="Repayment amount" className="w-full rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-white outline-none" />
                  <select value={repayAccountId} onChange={(e) => setRepayAccountId(e.target.value)} className="w-full rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-2 text-white">
                    <option value="">No linked account</option>
                    {overview?.accounts.map((a) => (
                      <option key={a.id} value={a.id}>{a.name} ({a.currency})</option>
                    ))}
                  </select>
                </>
              )}

              {modal === 'budget' && (
                <>
                  <input value={budgetCategory} onChange={(e) => setBudgetCategory(e.target.value)} placeholder="Category (e.g. Food, Rent, Transport)" className="w-full rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-white outline-none" />
                  <div className="grid grid-cols-2 gap-2">
                    <input type="number" value={budgetLimit} onChange={(e) => setBudgetLimit(e.target.value)} placeholder="Monthly limit" className="rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-white outline-none" />
                    <select value={budgetCurrency} onChange={(e) => setBudgetCurrency(e.target.value)} className="rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-2 text-white">
                      <option value="AED">AED</option>
                      <option value="INR">INR</option>
                      <option value="USD">USD</option>
                    </select>
                  </div>
                  <input value={budgetEntity} onChange={(e) => setBudgetEntity(e.target.value)} placeholder="Entity (Personal or All)" className="w-full rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-white outline-none" />
                </>
              )}
            </div>

            <div className="mt-4 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setModal(null)}
                className="cursor-pointer rounded-full border border-white/15 bg-white/[0.06] px-4 py-1.5 text-[12px] text-white/80 hover:bg-white/[0.12]"
              >
                Cancel
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={() => {
                  if (modal === 'account') void handleAddAccount();
                  if (modal === 'transaction') void handleAddTransaction();
                  if (modal === 'loan') void handleAddLoan();
                  if (modal === 'repay') void handleRepayLoan();
                  if (modal === 'budget') void handleSaveBudget();
                }}
                className="cursor-pointer rounded-full border border-[#A9BCE1]/40 bg-[#A9BCE1]/25 px-4 py-1.5 text-[12px] font-medium text-white hover:bg-[#A9BCE1]/35 disabled:opacity-50"
              >
                {busy ? 'Saving…' : 'Save'}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

function KpiCard({
  label,
  value,
  converted,
  sub,
  icon,
  accent = 'normal',
}: {
  label: string;
  value: string;
  converted?: string | null;
  sub: string;
  icon: React.ReactNode;
  accent?: 'normal' | 'danger';
}) {
  return (
    <div
      className={`rounded-[16px] border p-3.5 ${
        accent === 'danger'
          ? 'border-rose-400/35 bg-rose-400/[0.08]'
          : 'border-white/12 bg-black/20'
      }`}
    >
      <div className="flex items-center justify-between text-[11px] text-white/55">
        <span className="truncate">{label}</span>
        {icon}
      </div>
      <p className="mt-1.5 text-[19px] font-semibold tabular-nums text-white">
        {value}
      </p>
      {converted && (
        <p className="text-[11px] font-medium tabular-nums text-[#A9BCE1]">
          {converted}
        </p>
      )}
      <p className="mt-0.5 truncate text-[10.5px] text-white/50">{sub}</p>
    </div>
  );
}
