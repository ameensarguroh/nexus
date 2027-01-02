import { useMemo, useState } from 'react';
import {
  CalendarDays,
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Pause,
  Pencil,
  Play,
  Plus,
  RotateCcw,
  Search,
  Table2,
  Trash2,
} from 'lucide-react';
import { getErrorMessage, nexusApi } from '../../services/api';
import type {
  BillOccurrence,
  BillsDashboard,
  FinanceAccount,
  RecurringExpenseRule,
} from '../../types/models';

interface BillsRecurringTabProps {
  dashboard: BillsDashboard;
  accounts: FinanceAccount[];
  fxRate: number | null;
  onRefresh: () => Promise<void>;
  onNotify: (msg: string) => void;
}

type BillFilter = 'all' | 'due_today' | 'upcoming' | 'paid' | 'overdue' | 'rules';

function fmtOriginal(currency: string, amount: number): string {
  const sym = currency === 'INR' ? '₹' : `${currency} `;
  return `${sym}${amount.toLocaleString(undefined, {
    minimumFractionDigits: amount % 1 === 0 ? 0 : 2,
    maximumFractionDigits: 2,
  })}`;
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

function statusBadge(status: string): { label: string; cls: string } {
  switch (status) {
    case 'paid':
      return {
        label: 'Paid',
        cls: 'border-emerald-400/35 bg-emerald-500/20 text-emerald-200',
      };
    case 'due_today':
      return {
        label: 'Due Today',
        cls: 'border-amber-400/40 bg-amber-500/20 text-amber-200',
      };
    case 'overdue':
      return {
        label: 'Overdue',
        cls: 'border-rose-400/40 bg-rose-500/20 text-rose-200',
      };
    default:
      return {
        label: 'Upcoming',
        cls: 'border-sky-400/35 bg-sky-500/20 text-sky-200',
      };
  }
}

function freqLabel(f: string): string {
  switch (f) {
    case 'weekly':
      return 'Weekly';
    case 'bimonthly':
      return 'Every 2 mo';
    case 'quarterly':
      return 'Quarterly';
    case 'half_yearly':
      return 'Half-yearly';
    case 'yearly':
      return 'Yearly';
    case 'custom':
      return 'Custom';
    default:
      return 'Monthly';
  }
}

export function BillsRecurringTab({
  dashboard,
  accounts,
  fxRate,
  onRefresh,
  onNotify,
}: BillsRecurringTabProps) {
  const [filter, setFilter] = useState<BillFilter>('all');
  const [viewMode, setViewMode] = useState<'table' | 'calendar'>('table');
  const [search, setSearch] = useState('');
  const [calMonth, setCalMonth] = useState(() => {
    const now = new Date();
    return { y: now.getFullYear(), m: now.getMonth() };
  });

  // Modals
  const [payModalBill, setPayModalBill] = useState<BillOccurrence | null>(null);
  const [payDate, setPayDate] = useState(() => new Date().toISOString().slice(0, 10));
  const [payAccountId, setPayAccountId] = useState('');
  const [undoBill, setUndoBill] = useState<BillOccurrence | null>(null);
  const [deleteBill, setDeleteBill] = useState<BillOccurrence | null>(null);
  const [ruleModal, setRuleModal] = useState<'closed' | 'create' | 'edit'>('closed');
  const [editingRuleId, setEditingRuleId] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  // Rule form state
  const [rName, setRName] = useState('');
  const [rAmount, setRAmount] = useState('');
  const [rCurrency, setRCurrency] = useState('AED');
  const [rCategory, setRCategory] = useState('Housing');
  const [rEntity, setREntity] = useState('Personal');
  const [rFreq, setRFreq] = useState('monthly');
  const [rCustomDays, setRCustomDays] = useState('30');
  const [rDueDay, setRDueDay] = useState('5');
  const [rStart, setRStart] = useState(() => new Date().toISOString().slice(0, 10));
  const [rEnd, setREnd] = useState('');
  const [rAccountId, setRAccountId] = useState('');
  const [rReminder, setRReminder] = useState('3');
  const [rNotes, setRNotes] = useState('');

  const openCreateRule = () => {
    setEditingRuleId(null);
    setRName('');
    setRAmount('');
    setRCurrency('AED');
    setRCategory('Housing');
    setREntity('Personal');
    setRFreq('monthly');
    setRCustomDays('30');
    setRDueDay('5');
    setRStart(new Date().toISOString().slice(0, 10));
    setREnd('');
    setRAccountId('');
    setRReminder('3');
    setRNotes('');
    setRuleModal('create');
  };

  const openEditRule = (rule: RecurringExpenseRule) => {
    setEditingRuleId(rule.id);
    setRName(rule.name);
    setRAmount(String(rule.amount));
    setRCurrency(rule.currency);
    setRCategory(rule.category);
    setREntity(rule.entity);
    setRFreq(rule.frequency);
    setRCustomDays(String(rule.customIntervalDays ?? 30));
    setRDueDay(String(rule.dueDay));
    setRStart(rule.startDate);
    setREnd(rule.endDate ?? '');
    setRAccountId(rule.accountId ?? '');
    setRReminder(String(rule.reminderDaysBefore));
    setRNotes(rule.notes);
    setRuleModal('edit');
  };

  const handleSaveRule = async () => {
    const amount = Number(rAmount);
    if (!rName.trim() || !amount || amount <= 0) return;
    setBusy(true);
    try {
      const payload = {
        name: rName.trim(),
        amount,
        currency: rCurrency,
        category: rCategory.trim() || 'General',
        entity: rEntity.trim() || 'Personal',
        frequency: rFreq,
        customIntervalDays: rFreq === 'custom' ? Math.max(1, Number(rCustomDays || 30)) : null,
        dueDay: Math.max(1, Math.min(31, Number(rDueDay || 1))),
        startDate: rStart,
        endDate: rEnd.trim() || null,
        accountId: rAccountId || null,
        reminderDaysBefore: Math.max(0, Number(rReminder || 3)),
        notes: rNotes.trim(),
      };
      if (ruleModal === 'edit' && editingRuleId) {
        await nexusApi.updateRecurringRule({ id: editingRuleId, ...payload });
        onNotify('Recurring expense updated.');
      } else {
        await nexusApi.createRecurringRule(payload);
        onNotify('Recurring expense created & upcoming bills scheduled.');
      }
      setRuleModal('closed');
      await onRefresh();
    } catch (err) {
      onNotify(getErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleConfirmPay = async () => {
    if (!payModalBill || busy) return;
    setBusy(true);
    try {
      await nexusApi.markBillPaid({
        billId: payModalBill.id,
        paidDate: payDate,
        accountId: payAccountId || null,
      });
      onNotify(`Marked "${payModalBill.name}" as paid.`);
      setPayModalBill(null);
      await onRefresh();
    } catch (err) {
      onNotify(getErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleConfirmUndo = async () => {
    if (!undoBill || busy) return;
    setBusy(true);
    try {
      await nexusApi.undoBillPayment(undoBill.id);
      onNotify(`Reversed payment for "${undoBill.name}".`);
      setUndoBill(null);
      await onRefresh();
    } catch (err) {
      onNotify(getErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const filteredBills = useMemo(() => {
    let base: BillOccurrence[] = dashboard.allBills;
    if (filter === 'due_today') base = dashboard.dueToday;
    if (filter === 'upcoming') base = dashboard.upcoming;
    if (filter === 'paid') base = dashboard.paidThisMonth;
    if (filter === 'overdue') base = dashboard.overdue;
    const q = search.trim().toLowerCase();
    if (!q) return base;
    return base.filter(
      (b) =>
        b.name.toLowerCase().includes(q) ||
        b.category.toLowerCase().includes(q) ||
        b.entity.toLowerCase().includes(q)
    );
  }, [dashboard, filter, search]);

  const filteredRules = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return dashboard.rules;
    return dashboard.rules.filter(
      (r) =>
        r.name.toLowerCase().includes(q) ||
        r.category.toLowerCase().includes(q) ||
        r.entity.toLowerCase().includes(q)
    );
  }, [dashboard.rules, search]);

  // Mini Calendar Grid for Payment Deadlines
  const calendarCells = useMemo(() => {
    const firstDay = new Date(calMonth.y, calMonth.m, 1).getDay();
    const daysInMonth = new Date(calMonth.y, calMonth.m + 1, 0).getDate();
    const prefix = `${calMonth.y}-${String(calMonth.m + 1).padStart(2, '0')}`;
    const cells: { day: number | null; bills: BillOccurrence[] }[] = [];
    for (let i = 0; i < firstDay; i++) cells.push({ day: null, bills: [] });
    for (let d = 1; d <= daysInMonth; d++) {
      const dateStr = `${prefix}-${String(d).padStart(2, '0')}`;
      cells.push({
        day: d,
        bills: dashboard.allBills.filter((b) => b.dueDate === dateStr),
      });
    }
    return cells;
  }, [calMonth, dashboard.allBills]);

  return (
    <div className="space-y-4">
      {/* Status Summary Cards */}
      <div className="grid grid-cols-2 gap-2.5 lg:grid-cols-5">
        <SummaryTile
          label="Due Today"
          count={dashboard.dueToday.length}
          accent="border-amber-400/35 bg-amber-500/12 text-amber-200"
          onClick={() => setFilter('due_today')}
        />
        <SummaryTile
          label="Upcoming"
          count={dashboard.upcoming.length}
          accent="border-sky-400/30 bg-sky-500/12 text-sky-200"
          onClick={() => setFilter('upcoming')}
        />
        <SummaryTile
          label="Paid This Month"
          count={dashboard.paidThisMonth.length}
          accent="border-emerald-400/30 bg-emerald-500/12 text-emerald-200"
          onClick={() => setFilter('paid')}
        />
        <SummaryTile
          label="Overdue"
          count={dashboard.overdue.length}
          accent="border-rose-400/35 bg-rose-500/12 text-rose-200"
          onClick={() => setFilter('overdue')}
        />
        <SummaryTile
          label="Active Recurring"
          count={dashboard.rules.filter((r) => r.status === 'active').length}
          accent="border-[#A9BCE1]/35 bg-[#A9BCE1]/12 text-[#A9BCE1]"
          onClick={() => setFilter('rules')}
        />
      </div>

      {/* Controls Bar */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-1">
          {(
            [
              ['all', 'All'],
              ['due_today', 'Due Today'],
              ['upcoming', 'Upcoming'],
              ['paid', 'Paid'],
              ['overdue', 'Overdue'],
              ['rules', 'Active Recurring'],
            ] as const
          ).map(([k, label]) => (
            <button
              key={k}
              type="button"
              onClick={() => setFilter(k)}
              className={`cursor-pointer rounded-full px-2.5 py-1 text-[11.5px] font-medium transition ${
                filter === k
                  ? 'border border-[#A9BCE1]/50 bg-[#A9BCE1]/20 text-white'
                  : 'border border-white/10 bg-white/[0.04] text-white/60 hover:text-white'
              }`}
            >
              {label}
            </button>
          ))}
        </div>

        <div className="flex items-center gap-2">
          <div className="relative">
            <Search className="absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-white/40" />
            <input
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Search bills…"
              className="w-[155px] rounded-full border border-white/12 bg-black/25 py-1 pl-8 pr-3 text-[11.5px] text-white placeholder-white/40 outline-none focus:border-[#A9BCE1]/50"
            />
          </div>

          {filter !== 'rules' && (
            <div className="flex items-center rounded-full border border-white/12 bg-white/[0.05] p-0.5">
              <button
                type="button"
                onClick={() => setViewMode('table')}
                className={`cursor-pointer rounded-full p-1 ${
                  viewMode === 'table' ? 'bg-white/20 text-white' : 'text-white/50'
                }`}
                title="Table view"
              >
                <Table2 className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={() => setViewMode('calendar')}
                className={`cursor-pointer rounded-full p-1 ${
                  viewMode === 'calendar' ? 'bg-white/20 text-white' : 'text-white/50'
                }`}
                title="Calendar view"
              >
                <CalendarDays className="h-3.5 w-3.5" />
              </button>
            </div>
          )}

          <button
            type="button"
            onClick={openCreateRule}
            className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[#A9BCE1]/40 bg-[#A9BCE1]/20 px-3 py-1 text-[11.5px] font-medium text-white hover:bg-[#A9BCE1]/30"
          >
            <Plus className="h-3.5 w-3.5" /> Add Recurring
          </button>
        </div>
      </div>

      {/* RECURRING RULES MANAGEMENT */}
      {filter === 'rules' ? (
        <div className="rounded-[18px] border border-white/12 bg-black/20 p-3">
          {filteredRules.length === 0 ? (
            <p className="py-6 text-center text-[12.5px] text-white/50">
              No recurring expenses yet. Click &ldquo;+ Add Recurring&rdquo; to schedule Rent, Mess, Mobile Recharge, Internet, or Subscriptions.
            </p>
          ) : (
            <div className="space-y-1.5">
              {filteredRules.map((r) => {
                const conv = fmtConverted(r.currency, r.amount, fxRate);
                return (
                  <div
                    key={r.id}
                    className="flex flex-wrap items-center justify-between gap-2 rounded-[12px] border border-white/8 bg-white/[0.04] px-3 py-2 text-[12px]"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="truncate font-semibold text-white">
                        {r.name}{' '}
                        <span
                          className={`ml-1.5 rounded-full border px-1.5 py-0.5 text-[9.5px] ${
                            r.status === 'active'
                              ? 'border-emerald-400/30 bg-emerald-500/15 text-emerald-200'
                              : 'border-white/15 bg-white/10 text-white/55'
                          }`}
                        >
                          {r.status}
                        </span>
                      </p>
                      <p className="text-[10.5px] text-white/50">
                        {r.category} • {r.entity} • {freqLabel(r.frequency)} • Day {r.dueDay}
                        {r.accountName ? ` • ${r.accountName}` : ''}
                      </p>
                    </div>
                    <div className="flex items-center gap-3">
                      <div className="text-right">
                        <p className="font-semibold tabular-nums text-white">
                          {fmtOriginal(r.currency, r.amount)}
                        </p>
                        {conv && <p className="text-[10px] text-white/45">{conv}</p>}
                      </div>
                      <button
                        type="button"
                        onClick={async () => {
                          await nexusApi.updateRecurringRule({
                            id: r.id,
                            status: r.status === 'active' ? 'paused' : 'active',
                          });
                          await onRefresh();
                        }}
                        className="cursor-pointer rounded p-1 text-white/60 hover:bg-white/10 hover:text-white"
                        title={r.status === 'active' ? 'Pause' : 'Resume'}
                      >
                        {r.status === 'active' ? (
                          <Pause className="h-3.5 w-3.5" />
                        ) : (
                          <Play className="h-3.5 w-3.5" />
                        )}
                      </button>
                      <button
                        type="button"
                        onClick={() => openEditRule(r)}
                        className="cursor-pointer rounded p-1 text-white/60 hover:bg-white/10 hover:text-white"
                        title="Edit"
                      >
                        <Pencil className="h-3.5 w-3.5" />
                      </button>
                      <button
                        type="button"
                        onClick={async () => {
                          await nexusApi.deleteRecurringRule(r.id);
                          onNotify(`Deleted recurring rule "${r.name}".`);
                          await onRefresh();
                        }}
                        className="cursor-pointer rounded p-1 text-white/40 hover:bg-rose-400/15 hover:text-rose-300"
                        title="Delete"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      ) : viewMode === 'calendar' ? (
        /* PAYMENT DEADLINES CALENDAR */
        <div className="rounded-[18px] border border-white/12 bg-black/20 p-4">
          <div className="mb-3 flex items-center justify-between">
            <button
              type="button"
              onClick={() =>
                setCalMonth((p) => (p.m === 0 ? { y: p.y - 1, m: 11 } : { y: p.y, m: p.m - 1 }))
              }
              className="cursor-pointer rounded-full border border-white/12 bg-white/[0.06] p-1 text-white/75 hover:bg-white/15"
            >
              <ChevronLeft className="h-4 w-4" />
            </button>
            <h4 className="text-[13.5px] font-semibold text-white">
              {new Date(calMonth.y, calMonth.m, 1).toLocaleDateString('en-US', {
                month: 'long',
                year: 'numeric',
              })}
            </h4>
            <button
              type="button"
              onClick={() =>
                setCalMonth((p) => (p.m === 11 ? { y: p.y + 1, m: 0 } : { y: p.y, m: p.m + 1 }))
              }
              className="cursor-pointer rounded-full border border-white/12 bg-white/[0.06] p-1 text-white/75 hover:bg-white/15"
            >
              <ChevronRight className="h-4 w-4" />
            </button>
          </div>
          <div className="grid grid-cols-7 gap-1 text-center text-[10px] font-semibold text-white/45">
            {['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'].map((d) => (
              <div key={d}>{d}</div>
            ))}
          </div>
          <div className="mt-1.5 grid grid-cols-7 gap-1">
            {calendarCells.map((cell, i) => (
              <div
                key={i}
                className="min-h-[62px] rounded-[10px] border border-white/8 bg-white/[0.03] p-1 text-[10px]"
              >
                {cell.day && (
                  <>
                    <div className="font-semibold text-white/60">{cell.day}</div>
                    <div className="mt-0.5 space-y-0.5">
                      {cell.bills.slice(0, 2).map((b) => {
                        const badge = statusBadge(b.displayStatus);
                        return (
                          <button
                            key={b.id}
                            type="button"
                            onClick={() =>
                              b.status === 'paid'
                                ? setUndoBill(b)
                                : (setPayModalBill(b), setPayDate(new Date().toISOString().slice(0, 10)))
                            }
                            className={`block w-full cursor-pointer truncate rounded border px-1 py-0.5 text-left text-[9px] ${badge.cls}`}
                          >
                            {b.name}
                          </button>
                        );
                      })}
                    </div>
                  </>
                )}
              </div>
            ))}
          </div>
        </div>
      ) : (
        /* BILLS TABLE */
        <div className="overflow-x-auto rounded-[18px] border border-white/12 bg-black/20">
          {filteredBills.length === 0 ? (
            <p className="py-8 text-center text-[12.5px] text-white/50">
              No bills match this filter. Click &ldquo;+ Add Recurring&rdquo; to schedule recurring bills.
            </p>
          ) : (
            <table className="w-full text-left text-[12px]">
              <thead className="border-b border-white/10 bg-white/[0.04] text-[10.5px] uppercase tracking-wider text-white/50">
                <tr>
                  <th className="px-3.5 py-2.5">Expense</th>
                  <th className="px-3 py-2.5">Category</th>
                  <th className="px-3 py-2.5">Amount</th>
                  <th className="px-3 py-2.5">Due Date</th>
                  <th className="px-3 py-2.5">Frequency</th>
                  <th className="px-3 py-2.5">Status</th>
                  <th className="px-3.5 py-2.5 text-right">Action</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-white/8">
                {filteredBills.map((b) => {
                  const badge = statusBadge(b.displayStatus);
                  const conv = fmtConverted(b.currency, b.amount, fxRate);
                  return (
                    <tr key={b.id} className="hover:bg-white/[0.03]">
                      <td className="px-3.5 py-2.5 font-medium text-white">
                        {b.name}
                        <p className="text-[10px] font-normal text-white/45">{b.entity}</p>
                      </td>
                      <td className="px-3 py-2.5 text-white/70">{b.category}</td>
                      <td className="px-3 py-2.5">
                        <p className="font-semibold tabular-nums text-white">
                          {fmtOriginal(b.currency, b.amount)}
                        </p>
                        {conv && <p className="text-[10px] text-white/45">{conv}</p>}
                      </td>
                      <td className="px-3 py-2.5 tabular-nums text-white/75">{b.dueDate}</td>
                      <td className="px-3 py-2.5 text-white/65">{freqLabel(b.frequency)}</td>
                      <td className="px-3 py-2.5">
                        <span className={`inline-block rounded-full border px-2 py-0.5 text-[10px] font-medium ${badge.cls}`}>
                          {badge.label}
                        </span>
                      </td>
                      <td className="px-3.5 py-2.5 text-right">
                        <div className="inline-flex items-center gap-1.5">
                          {b.status === 'paid' ? (
                            <button
                              type="button"
                              onClick={() => setUndoBill(b)}
                              className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-white/15 bg-white/[0.06] px-2.5 py-1 text-[10.5px] text-white/75 hover:bg-white/12 hover:text-white"
                              title={`Paid on ${b.paidDate ?? b.dueDate}`}
                            >
                              <RotateCcw className="h-3 w-3" /> Undo
                            </button>
                          ) : (
                            <>
                              {b.ruleId && (
                                <button
                                  type="button"
                                  onClick={() => {
                                    const rule = dashboard.rules.find((r) => r.id === b.ruleId);
                                    if (rule) openEditRule(rule);
                                  }}
                                  className="cursor-pointer rounded-full border border-white/15 bg-white/[0.06] p-1.5 text-white/70 hover:bg-white/15 hover:text-white"
                                  title="Edit recurring expense / amount"
                                >
                                  <Pencil className="h-3 w-3" />
                                </button>
                              )}
                              <button
                                type="button"
                                onClick={() => {
                                  setPayModalBill(b);
                                  setPayDate(new Date().toISOString().slice(0, 10));
                                  setPayAccountId('');
                                }}
                                className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-emerald-400/40 bg-emerald-500/20 px-2.5 py-1 text-[10.5px] font-medium text-emerald-100 hover:bg-emerald-500/30"
                              >
                                <CheckCircle2 className="h-3 w-3" /> Mark Paid
                              </button>
                            </>
                          )}
                          <button
                            type="button"
                            onClick={() => setDeleteBill(b)}
                            className="cursor-pointer rounded-full border border-white/10 bg-white/[0.04] p-1.5 text-white/45 hover:border-rose-400/30 hover:bg-rose-400/15 hover:text-rose-300"
                            title="Delete bill / recurring expense"
                          >
                            <Trash2 className="h-3 w-3" />
                          </button>
                        </div>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>
      )}

      {/* MARK AS PAID MODAL */}
      {payModalBill && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-4 backdrop-blur-sm">
          <div className="w-full max-w-[390px] rounded-[22px] border border-white/20 bg-[#151B26] p-5 shadow-2xl">
            <h3 className="text-[15px] font-semibold text-white">Confirm Bill Payment</h3>
            <p className="mt-1 text-[12.5px] text-white/75">
              {payModalBill.name} —{' '}
              <span className="font-semibold text-white">
                {fmtOriginal(payModalBill.currency, payModalBill.amount)}
              </span>
            </p>
            <div className="mt-3 space-y-2.5 text-[12px]">
              <label className="block text-white/65">
                Payment Date
                <input
                  type="date"
                  value={payDate}
                  onChange={(e) => setPayDate(e.target.value)}
                  className="mt-1 w-full rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-2 text-white"
                />
              </label>
              <label className="block text-white/65">
                Payment Account
                <select
                  value={payAccountId}
                  onChange={(e) => setPayAccountId(e.target.value)}
                  className="mt-1 w-full rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-2 text-white"
                >
                  <option value="">Do not link account</option>
                  {accounts.map((a) => (
                    <option key={a.id} value={a.id}>
                      {a.name} ({a.currency} {a.balance})
                    </option>
                  ))}
                </select>
              </label>
            </div>
            <div className="mt-4 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setPayModalBill(null)}
                className="cursor-pointer rounded-full border border-white/15 bg-white/[0.06] px-4 py-1.5 text-[12px] text-white/80"
              >
                Cancel
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={() => void handleConfirmPay()}
                className="cursor-pointer rounded-full border border-emerald-400/40 bg-emerald-500/25 px-4 py-1.5 text-[12px] font-medium text-emerald-100 hover:bg-emerald-500/35 disabled:opacity-50"
              >
                {busy ? 'Recording…' : 'Confirm Paid'}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* DELETE BILL MODAL */}
      {deleteBill && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-4 backdrop-blur-sm">
          <div className="w-full max-w-[390px] rounded-[22px] border border-white/20 bg-[#151B26] p-5 shadow-2xl">
            <h3 className="text-[15px] font-semibold text-white">Delete Bill?</h3>
            <p className="mt-1.5 text-[12.5px] text-white/75">
              Choose what to delete for <strong>{deleteBill.name}</strong> ({fmtOriginal(deleteBill.currency, deleteBill.amount)}):
            </p>
            <div className="mt-4 flex flex-col gap-2">
              {deleteBill.ruleId && (
                <button
                  type="button"
                  disabled={busy}
                  onClick={async () => {
                    setBusy(true);
                    try {
                      await nexusApi.deleteRecurringRule(deleteBill.ruleId!);
                      onNotify(`Deleted "${deleteBill.name}" and its recurring schedule.`);
                      setDeleteBill(null);
                      await onRefresh();
                    } finally {
                      setBusy(false);
                    }
                  }}
                  className="w-full cursor-pointer rounded-full border border-rose-400/40 bg-rose-500/25 px-4 py-2 text-[12px] font-medium text-rose-100 hover:bg-rose-500/35 disabled:opacity-50"
                >
                  Delete Recurring Rule &amp; All Bills
                </button>
              )}
              <button
                type="button"
                disabled={busy}
                onClick={async () => {
                  setBusy(true);
                  try {
                    await nexusApi.deleteBillOccurrence(deleteBill.id);
                    onNotify(`Deleted "${deleteBill.name}" (${deleteBill.dueDate}).`);
                    setDeleteBill(null);
                    await onRefresh();
                  } finally {
                    setBusy(false);
                  }
                }}
                className="w-full cursor-pointer rounded-full border border-white/15 bg-white/[0.08] px-4 py-2 text-[12px] font-medium text-white hover:bg-white/15 disabled:opacity-50"
              >
                Delete Only This Entry ({deleteBill.dueDate})
              </button>
              <button
                type="button"
                onClick={() => setDeleteBill(null)}
                className="w-full cursor-pointer rounded-full border border-transparent px-4 py-1.5 text-[12px] text-white/60 hover:text-white"
              >
                Cancel
              </button>
            </div>
          </div>
        </div>
      )}

      {/* UNDO PAYMENT MODAL */}
      {undoBill && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-4 backdrop-blur-sm">
          <div className="w-full max-w-[380px] rounded-[22px] border border-white/20 bg-[#151B26] p-5 shadow-2xl">
            <h3 className="text-[15px] font-semibold text-white">Undo Payment?</h3>
            <p className="mt-1.5 text-[12.5px] text-white/75">
              This will mark <strong>{undoBill.name}</strong> ({fmtOriginal(undoBill.currency, undoBill.amount)}) as unpaid, delete its linked transaction, and restore the account balance.
            </p>
            <div className="mt-4 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setUndoBill(null)}
                className="cursor-pointer rounded-full border border-white/15 bg-white/[0.06] px-4 py-1.5 text-[12px] text-white/80"
              >
                Cancel
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={() => void handleConfirmUndo()}
                className="cursor-pointer rounded-full border border-rose-400/40 bg-rose-500/25 px-4 py-1.5 text-[12px] font-medium text-rose-100 hover:bg-rose-500/35 disabled:opacity-50"
              >
                {busy ? 'Reversing…' : 'Reverse Payment'}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* CREATE / EDIT RECURRING RULE MODAL */}
      {ruleModal !== 'closed' && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-4 backdrop-blur-sm">
          <div className="w-full max-w-[430px] rounded-[22px] border border-white/20 bg-[#151B26] p-5 shadow-2xl">
            <h3 className="text-[15px] font-semibold text-white">
              {ruleModal === 'edit' ? 'Edit Recurring Expense' : 'Add Recurring Expense'}
            </h3>
            <div className="mt-3 space-y-2.5 text-[12px]">
              <label className="block text-[11px] font-medium text-white/65">
                Expense Name
                <input value={rName} onChange={(e) => setRName(e.target.value)} placeholder="e.g. Rent, Mess, Mobile Recharge" className="mt-1 w-full rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-[12.5px] text-white outline-none focus:border-[#A9BCE1]/60" />
              </label>
              <div className="grid grid-cols-2 gap-2">
                <label className="block text-[11px] font-medium text-white/65">
                  Amount
                  <input type="number" step="any" value={rAmount} onChange={(e) => setRAmount(e.target.value)} placeholder="800" className="mt-1 w-full rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-[12.5px] text-white outline-none focus:border-[#A9BCE1]/60" />
                </label>
                <label className="block text-[11px] font-medium text-white/65">
                  Currency
                  <select value={rCurrency} onChange={(e) => setRCurrency(e.target.value)} className="mt-1 w-full rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-2 text-[12.5px] text-white">
                    <option value="AED">AED</option>
                    <option value="INR">INR</option>
                    <option value="USD">USD</option>
                  </select>
                </label>
              </div>
              <div className="grid grid-cols-2 gap-2">
                <label className="block text-[11px] font-medium text-white/65">
                  Category
                  <input value={rCategory} onChange={(e) => setRCategory(e.target.value)} placeholder="Housing, Food…" className="mt-1 w-full rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-[12.5px] text-white outline-none focus:border-[#A9BCE1]/60" />
                </label>
                <label className="block text-[11px] font-medium text-white/65">
                  Entity (Personal / Business)
                  <input value={rEntity} onChange={(e) => setREntity(e.target.value)} placeholder="Personal" className="mt-1 w-full rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-[12.5px] text-white outline-none focus:border-[#A9BCE1]/60" />
                </label>
              </div>
              <div className="grid grid-cols-2 gap-2">
                <label className="block text-[11px] font-medium text-white/65">
                  Frequency
                  <select value={rFreq} onChange={(e) => setRFreq(e.target.value)} className="mt-1 w-full rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-2 text-[12.5px] text-white">
                    <option value="weekly">Weekly</option>
                    <option value="monthly">Monthly</option>
                    <option value="bimonthly">Every 2 months</option>
                    <option value="quarterly">Quarterly</option>
                    <option value="half_yearly">Half-yearly</option>
                    <option value="yearly">Yearly</option>
                    <option value="custom">Custom interval</option>
                  </select>
                </label>
                {rFreq === 'custom' ? (
                  <label className="block text-[11px] font-medium text-white/65">
                    Repeat Every (Days)
                    <input type="number" value={rCustomDays} onChange={(e) => setRCustomDays(e.target.value)} placeholder="30" className="mt-1 w-full rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-[12.5px] text-white outline-none focus:border-[#A9BCE1]/60" />
                  </label>
                ) : (
                  <label className="block text-[11px] font-medium text-white/65">
                    Due Day of Month (1–31)
                    <input type="number" min={1} max={31} value={rDueDay} onChange={(e) => setRDueDay(e.target.value)} placeholder="5" className="mt-1 w-full rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-[12.5px] text-white outline-none focus:border-[#A9BCE1]/60" />
                  </label>
                )}
              </div>
              <div className="grid grid-cols-2 gap-2">
                <label className="block text-[11px] font-medium text-white/65">
                  Start Date
                  <input type="date" value={rStart} onChange={(e) => setRStart(e.target.value)} className="mt-1 w-full rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-1.5 text-[12px] text-white" />
                </label>
                <label className="block text-[11px] font-medium text-white/65">
                  End Date (optional)
                  <input type="date" value={rEnd} onChange={(e) => setREnd(e.target.value)} className="mt-1 w-full rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-1.5 text-[12px] text-white" />
                </label>
              </div>
              <div className="grid grid-cols-2 gap-2">
                <label className="block text-[11px] font-medium text-white/65">
                  Payment Account
                  <select value={rAccountId} onChange={(e) => setRAccountId(e.target.value)} className="mt-1 w-full rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-2 text-[12.5px] text-white">
                    <option value="">None (ask on payment)</option>
                    {accounts.map((a) => (
                      <option key={a.id} value={a.id}>{a.name} ({a.currency})</option>
                    ))}
                  </select>
                </label>
                <label className="block text-[11px] font-medium text-white/65">
                  Reminder (days before)
                  <input type="number" min={0} max={30} value={rReminder} onChange={(e) => setRReminder(e.target.value)} placeholder="3" className="mt-1 w-full rounded-[10px] border border-white/15 bg-black/30 px-3 py-2 text-[12.5px] text-white outline-none focus:border-[#A9BCE1]/60" />
                </label>
              </div>
            </div>
            <div className="mt-4 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setRuleModal('closed')}
                className="cursor-pointer rounded-full border border-white/15 bg-white/[0.06] px-4 py-1.5 text-[12px] text-white/80"
              >
                Cancel
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={() => void handleSaveRule()}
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

function SummaryTile({
  label,
  count,
  accent,
  onClick,
}: {
  label: string;
  count: number;
  accent: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`cursor-pointer rounded-[14px] border px-3 py-2.5 text-left transition hover:brightness-110 ${accent}`}
    >
      <p className="text-[10.5px] font-medium opacity-80">{label}</p>
      <p className="mt-0.5 text-[20px] font-semibold tabular-nums text-white">{count}</p>
    </button>
  );
}
