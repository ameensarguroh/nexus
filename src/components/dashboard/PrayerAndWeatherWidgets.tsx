import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Cloud,
  CloudDrizzle,
  CloudFog,
  CloudLightning,
  CloudRain,
  CloudSnow,
  Droplets,
  MapPin,
  MoonStar,
  RefreshCw,
  Search,
  Sun,
  Wind,
} from 'lucide-react';
import { AnimatePresence, motion } from 'motion/react';

interface CityLocation {
  city: string;
  country: string;
  latitude: number;
  longitude: number;
}

interface LiveWeatherData {
  temperatureC: number;
  feelsLikeC: number;
  humidity: number;
  windKmh: number;
  weatherCode: number;
  fetchedAt: number;
}

interface PrayerTimingsData {
  timings: Record<string, string>;
  hijriDate: string;
  dateKey: string;
  fetchedAt: number;
}

const LOCATION_STORAGE_KEY = 'nexus.dashboard.location';
const WEATHER_CACHE_KEY = 'nexus.dashboard.weatherCache';
const PRAYER_CACHE_KEY = 'nexus.dashboard.prayerCache';

const DEFAULT_LOCATION: CityLocation = {
  city: 'Dubai',
  country: 'United Arab Emirates',
  latitude: 25.2048,
  longitude: 55.2708,
};

function weatherCodeLabel(code: number): string {
  if (code === 0) return 'Clear Sky';
  if (code <= 2) return 'Partly Cloudy';
  if (code === 3) return 'Cloudy';
  if (code === 45 || code === 48) return 'Foggy';
  if (code >= 51 && code <= 57) return 'Drizzle';
  if (code >= 61 && code <= 67) return 'Rain';
  if (code >= 71 && code <= 77) return 'Snow';
  if (code >= 80 && code <= 82) return 'Rain Showers';
  if (code >= 95) return 'Thunderstorm';
  return 'Clear';
}

function WeatherIcon({ code, className }: { code: number; className?: string }) {
  if (code === 0 || code === 1) return <Sun className={className} />;
  if (code === 2 || code === 3) return <Cloud className={className} />;
  if (code === 45 || code === 48) return <CloudFog className={className} />;
  if (code >= 51 && code <= 57) return <CloudDrizzle className={className} />;
  if ((code >= 61 && code <= 67) || (code >= 80 && code <= 82))
    return <CloudRain className={className} />;
  if (code >= 71 && code <= 77) return <CloudSnow className={className} />;
  if (code >= 95) return <CloudLightning className={className} />;
  return <Sun className={className} />;
}

const PRAYER_LIST = ['Fajr', 'Sunrise', 'Dhuhr', 'Asr', 'Maghrib', 'Isha'] as const;
const OBLIGATORY_PRAYERS = ['Fajr', 'Dhuhr', 'Asr', 'Maghrib', 'Isha'] as const;

function parsePrayerMinutes(hhmm: string): number {
  const clean = hhmm.split(' ')[0] ?? hhmm;
  const [h, m] = clean.split(':').map((n) => parseInt(n, 10));
  if (Number.isNaN(h) || Number.isNaN(m)) return -1;
  return h * 60 + m;
}

function format12Hour(hhmm: string): string {
  const clean = hhmm.split(' ')[0] ?? hhmm;
  const [h, m] = clean.split(':').map((n) => parseInt(n, 10));
  if (Number.isNaN(h) || Number.isNaN(m)) return clean;
  const period = h >= 12 ? 'PM' : 'AM';
  const h12 = h % 12 === 0 ? 12 : h % 12;
  return `${h12}:${String(m).padStart(2, '0')} ${period}`;
}

function formatCountdown(minsLeft: number): string {
  if (minsLeft <= 0) return 'now';
  const h = Math.floor(minsLeft / 60);
  const m = minsLeft % 60;
  if (h === 0) return `${m}m`;
  return `${h}h ${m}m`;
}

interface AdhkarGuide {
  title: string;
  surah: string;
  tasbeeh: string[];
  note: string;
}

function getAdhkarForCurrentWindow(currentPeriod: string): AdhkarGuide {
  switch (currentPeriod) {
    case 'Fajr':
      return {
        title: 'Morning Adhkar (Subah ke Waqt)',
        surah: 'Surah Yasin & Ayat al-Kursi',
        tasbeeh: [
          'SubhanAllah wa bihamdihi (100x)',
          '3 Quls — Ikhlas, Falaq, Nas (3x each)',
          'Astaghfirullah (100x)',
        ],
        note: 'Start your day with barakah and protection after Fajr.',
      };
    case 'Dhuhr':
      return {
        title: 'Midday Adhkar (Dhuhr ka Waqt)',
        surah: 'Ayat al-Kursi after Salah',
        tasbeeh: [
          'SubhanAllah (33x) • Alhamdulillah (33x) • Allahu Akbar (34x)',
          'La ilaha illallah wahdahu la sharika lah',
          'Durood Ibrahim (10x)',
        ],
        note: 'Pause from work, renew your intention, and keep remembrance light.',
      };
    case 'Asr':
      return {
        title: 'Afternoon Adhkar (Asr ka Waqt)',
        surah: 'Surah Al-Asr & Evening Adhkar prep',
        tasbeeh: [
          'SubhanAllah wa bihamdihi (33x)',
          'La hawla wa la quwwata illa billah',
          'Astaghfirullah al-Azim (33x)',
        ],
        note: 'Blessed afternoon hours before Maghrib — make sincere dua.',
      };
    case 'Maghrib':
      return {
        title: 'Evening Adhkar (Shaam ke Waqt)',
        surah: 'Surah Al-Waqiah & Ayat al-Kursi',
        tasbeeh: [
          '3 Quls — Ikhlas, Falaq, Nas (3x each)',
          'Bismillahil-ladhi la yadurru... (3x)',
          'Tasbeeh Fatimi (33 / 33 / 34)',
        ],
        note: 'Best time for Evening Adhkar for peace and protection tonight.',
      };
    default:
      return {
        title: 'Night Adhkar (Isha / Sone se Pehle)',
        surah: 'Surah Al-Mulk & last 2 ayahs of Al-Baqarah',
        tasbeeh: [
          'SubhanAllah (33x) • Alhamdulillah (33x) • Allahu Akbar (34x)',
          'Ayat al-Kursi before sleep',
          '3 Quls & wipe over body (3x)',
        ],
        note: 'End the night with Surah Al-Mulk and calm gratitude.',
      };
  }
}

export function PrayerAndWeatherWidgets({
  fallbackTempC,
}: {
  fallbackTempC: number;
}) {
  const [location, setLocation] = useState<CityLocation>(() => {
    try {
      const saved = window.localStorage.getItem(LOCATION_STORAGE_KEY);
      if (saved) return JSON.parse(saved) as CityLocation;
    } catch {
      // ignore
    }
    return DEFAULT_LOCATION;
  });

  const [weather, setWeather] = useState<LiveWeatherData | null>(() => {
    try {
      const saved = window.localStorage.getItem(WEATHER_CACHE_KEY);
      if (saved) return JSON.parse(saved) as LiveWeatherData;
    } catch {
      // ignore
    }
    return null;
  });

  const [prayer, setPrayer] = useState<PrayerTimingsData | null>(() => {
    try {
      const saved = window.localStorage.getItem(PRAYER_CACHE_KEY);
      if (saved) return JSON.parse(saved) as PrayerTimingsData;
    } catch {
      // ignore
    }
    return null;
  });

  const [openMenu, setOpenMenu] = useState<'none' | 'prayer' | 'weather'>('none');
  const [loadingWeather, setLoadingWeather] = useState(false);
  const [loadingPrayer, setLoadingPrayer] = useState(false);
  const [cityQuery, setCityQuery] = useState('');
  const [searchingCity, setSearchingCity] = useState(false);
  const [now, setNow] = useState<Date>(() => new Date());
  const containerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), 30_000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    if (openMenu === 'none') return;
    const onPointerDown = (e: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpenMenu('none');
      }
    };
    window.addEventListener('mousedown', onPointerDown);
    return () => window.removeEventListener('mousedown', onPointerDown);
  }, [openMenu]);

  const fetchWeather = useCallback(async (loc: CityLocation) => {
    setLoadingWeather(true);
    try {
      const url = `https://api.open-meteo.com/v1/forecast?latitude=${loc.latitude}&longitude=${loc.longitude}&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m&timezone=auto`;
      const res = await fetch(url);
      if (!res.ok) return;
      const json = await res.json();
      const cur = json?.current;
      if (!cur) return;
      const data: LiveWeatherData = {
        temperatureC: Math.round(Number(cur.temperature_2m)),
        feelsLikeC: Math.round(Number(cur.apparent_temperature)),
        humidity: Math.round(Number(cur.relative_humidity_2m)),
        windKmh: Math.round(Number(cur.wind_speed_10m)),
        weatherCode: Number(cur.weather_code ?? 0),
        fetchedAt: Date.now(),
      };
      setWeather(data);
      try {
        window.localStorage.setItem(WEATHER_CACHE_KEY, JSON.stringify(data));
      } catch {
        // ignore
      }
    } catch {
      // keep cached
    } finally {
      setLoadingWeather(false);
    }
  }, []);

  const fetchPrayerTimes = useCallback(async (loc: CityLocation) => {
    setLoadingPrayer(true);
    try {
      const dateKey = new Date().toISOString().slice(0, 10);
      const url = `https://api.aladhan.com/v1/timingsByCity?city=${encodeURIComponent(
        loc.city
      )}&country=${encodeURIComponent(loc.country)}&method=8`;
      const res = await fetch(url);
      if (!res.ok) return;
      const json = await res.json();
      const dataNode = json?.data;
      if (!dataNode?.timings) return;
      const hijri = dataNode.date?.hijri;
      const hijriDate = hijri
        ? `${hijri.day} ${hijri.month?.en ?? ''} ${hijri.year ?? ''} AH`
        : '';
      const payload: PrayerTimingsData = {
        timings: dataNode.timings,
        hijriDate,
        dateKey,
        fetchedAt: Date.now(),
      };
      setPrayer(payload);
      try {
        window.localStorage.setItem(PRAYER_CACHE_KEY, JSON.stringify(payload));
      } catch {
        // ignore
      }
    } catch {
      // keep cached
    } finally {
      setLoadingPrayer(false);
    }
  }, []);

  useEffect(() => {
    void fetchWeather(location);
    void fetchPrayerTimes(location);
    const interval = window.setInterval(() => {
      void fetchWeather(location);
    }, 15 * 60_000);
    return () => window.clearInterval(interval);
  }, [location, fetchWeather, fetchPrayerTimes]);

  const handleCitySearch = async () => {
    const q = cityQuery.trim();
    if (!q) return;
    setSearchingCity(true);
    try {
      const url = `https://geocoding-api.open-meteo.com/v1/search?name=${encodeURIComponent(
        q
      )}&count=1&language=en&format=json`;
      const res = await fetch(url);
      const json = await res.json();
      const hit = json?.results?.[0];
      if (!hit) return;
      const nextLoc: CityLocation = {
        city: hit.name,
        country: hit.country ?? '',
        latitude: Number(hit.latitude),
        longitude: Number(hit.longitude),
      };
      setLocation(nextLoc);
      setCityQuery('');
      try {
        window.localStorage.setItem(LOCATION_STORAGE_KEY, JSON.stringify(nextLoc));
      } catch {
        // ignore
      }
    } catch {
      // ignore
    } finally {
      setSearchingCity(false);
    }
  };

  const prayerInfo = useMemo(() => {
    if (!prayer?.timings) return null;
    const nowMins = now.getHours() * 60 + now.getMinutes();
    let upcomingName: string = 'Fajr';
    let upcomingTimeRaw: string = prayer.timings.Fajr ?? '05:30';
    let minsLeft = 0;
    let currentPeriod: string = 'Isha';

    for (let i = 0; i < OBLIGATORY_PRAYERS.length; i++) {
      const name = OBLIGATORY_PRAYERS[i];
      const raw = prayer.timings[name];
      if (!raw) continue;
      const m = parsePrayerMinutes(raw);
      if (m > nowMins) {
        upcomingName = name;
        upcomingTimeRaw = raw;
        minsLeft = m - nowMins;
        currentPeriod = i === 0 ? 'Isha' : OBLIGATORY_PRAYERS[i - 1];
        return { upcomingName, upcomingTimeRaw, minsLeft, currentPeriod };
      }
    }

    // After Isha -> next is tomorrow's Fajr
    const fajrMins = parsePrayerMinutes(prayer.timings.Fajr ?? '05:30');
    minsLeft = 24 * 60 - nowMins + Math.max(0, fajrMins);
    return {
      upcomingName: 'Fajr',
      upcomingTimeRaw: prayer.timings.Fajr ?? '05:30',
      minsLeft,
      currentPeriod: 'Isha',
    };
  }, [prayer, now]);

  const adhkar = getAdhkarForCurrentWindow(prayerInfo?.currentPeriod ?? 'Fajr');
  const displayTemp = weather?.temperatureC ?? fallbackTempC;

  return (
    <div ref={containerRef} className="relative flex shrink-0 items-center gap-3">
      {/* Upcoming Namaz & Adhkar Pill (LEFT of Weather) */}
      <button
        type="button"
        onClick={() => setOpenMenu((m) => (m === 'prayer' ? 'none' : 'prayer'))}
        className="flex h-[62px] cursor-pointer items-center gap-3 rounded-[25px] px-4 py-2 text-left transition hover:brightness-110 active:scale-[0.98]"
        style={{
          background: 'var(--bg-weather-pill)',
          border: 'var(--border-weather)',
          backdropFilter: 'blur(var(--blur-header))',
          WebkitBackdropFilter: 'blur(var(--blur-header))',
        }}
        title="View Namaz times & current Adhkar"
      >
        <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-[#A9BCE1]/15 text-[#A9BCE1]">
          <MoonStar className="h-4.5 w-4.5" />
        </div>
        <div className="flex flex-col leading-tight">
          <div className="flex items-center gap-1.5">
            <span className="text-[14px] font-semibold text-white">
              {prayerInfo ? prayerInfo.upcomingName : 'Namaz'}
            </span>
            <span className="text-[12.5px] font-medium tabular-nums text-[#A9BCE1]">
              {prayerInfo ? format12Hour(prayerInfo.upcomingTimeRaw) : loadingPrayer ? '…' : '--:--'}
            </span>
          </div>
          <span className="mt-0.5 text-[11px] text-white/60">
            {prayerInfo
              ? `in ${formatCountdown(prayerInfo.minsLeft)} • Adhkar`
              : 'Tap for prayer times'}
          </span>
        </div>
      </button>

      {/* Live Weather Pill (RIGHT) */}
      <button
        type="button"
        onClick={() => setOpenMenu((m) => (m === 'weather' ? 'none' : 'weather'))}
        className="flex h-[62px] min-w-[235px] cursor-pointer items-center gap-3.5 rounded-[25px] px-[18px] py-[10px] text-left transition hover:brightness-110 active:scale-[0.98]"
        style={{
          background: 'var(--bg-weather-pill)',
          border: 'var(--border-weather)',
          backdropFilter: 'blur(var(--blur-header))',
          WebkitBackdropFilter: 'blur(var(--blur-header))',
        }}
        title="Live weather (Open-Meteo API) — tap to change city"
      >
        <div className="flex items-center gap-2">
          <WeatherIcon
            code={weather?.weatherCode ?? 0}
            className="h-5 w-5 text-[#FFDA66]"
          />
          <span className="text-[28px] font-medium leading-[28px] tracking-[-0.02em] text-white tabular-nums">
            {displayTemp}°C
          </span>
        </div>
        <div className="min-w-0">
          <p className="truncate text-[13px] font-medium leading-tight text-white/95">
            {location.city},
          </p>
          <p className="truncate text-[11px] leading-tight text-white/60">
            {weather ? weatherCodeLabel(weather.weatherCode) : location.country}
          </p>
        </div>
      </button>

      {/* Namaz & Adhkar Popover */}
      <AnimatePresence>
        {openMenu === 'prayer' && (
          <motion.div
            initial={{ opacity: 0, y: 6, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 6, scale: 0.98 }}
            transition={{ duration: 0.16, ease: 'easeOut' }}
            className="absolute top-[72px] right-[120px] z-50 w-[355px] rounded-[22px] p-4 shadow-2xl"
            style={{
              background: 'rgba(16, 22, 31, 0.96)',
              border: '1px solid rgba(255, 255, 255, 0.16)',
              backdropFilter: 'blur(18px)',
              WebkitBackdropFilter: 'blur(18px)',
            }}
          >
            <div className="flex items-start justify-between gap-2">
              <div>
                <h3 className="text-[14px] font-semibold text-white">
                  Namaz Times • {location.city}
                </h3>
                <p className="text-[11px] text-[#A9BCE1]">
                  {prayer?.hijriDate || 'AlAdhan API'}
                </p>
              </div>
              <button
                type="button"
                onClick={() => void fetchPrayerTimes(location)}
                className="cursor-pointer rounded-full border border-white/12 bg-white/[0.06] p-1.5 text-white/65 hover:bg-white/15 hover:text-white"
                title="Refresh prayer times"
              >
                <RefreshCw className={`h-3.5 w-3.5 ${loadingPrayer ? 'animate-spin' : ''}`} />
              </button>
            </div>

            <div className="mt-3 grid grid-cols-3 gap-1.5">
              {PRAYER_LIST.map((name) => {
                const raw = prayer?.timings?.[name];
                const isNext = prayerInfo?.upcomingName === name;
                return (
                  <div
                    key={name}
                    className={`rounded-[12px] border px-2.5 py-2 text-center ${
                      isNext
                        ? 'border-[#A9BCE1]/50 bg-[#A9BCE1]/20 text-white'
                        : 'border-white/8 bg-white/[0.04] text-white/75'
                    }`}
                  >
                    <p className="text-[10.5px] font-medium text-white/65">{name}</p>
                    <p className="mt-0.5 text-[12px] font-semibold tabular-nums">
                      {raw ? format12Hour(raw) : '--:--'}
                    </p>
                  </div>
                );
              })}
            </div>

            {/* Current Time Adhkar / Surah / Tasbeeh */}
            <div className="mt-3.5 rounded-[14px] border border-emerald-400/20 bg-emerald-400/[0.08] p-3">
              <p className="text-[11.5px] font-semibold text-emerald-200">
                {adhkar.title}
              </p>
              <p className="mt-1 text-[11px] text-white/80">
                <span className="font-semibold text-white">Surah:</span> {adhkar.surah}
              </p>
              <ul className="mt-1.5 space-y-1 text-[11px] text-white/75">
                {adhkar.tasbeeh.map((line) => (
                  <li key={line} className="flex items-start gap-1.5">
                    <span className="mt-1 h-1 w-1 shrink-0 rounded-full bg-emerald-300" />
                    <span>{line}</span>
                  </li>
                ))}
              </ul>
              <p className="mt-2 text-[10.5px] italic text-white/55">{adhkar.note}</p>
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Live Weather Popover */}
      <AnimatePresence>
        {openMenu === 'weather' && (
          <motion.div
            initial={{ opacity: 0, y: 6, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 6, scale: 0.98 }}
            transition={{ duration: 0.16, ease: 'easeOut' }}
            className="absolute top-[72px] right-0 z-50 w-[300px] rounded-[22px] p-4 shadow-2xl"
            style={{
              background: 'rgba(16, 22, 31, 0.96)',
              border: '1px solid rgba(255, 255, 255, 0.16)',
              backdropFilter: 'blur(18px)',
              WebkitBackdropFilter: 'blur(18px)',
            }}
          >
            <div className="flex items-start justify-between">
              <div>
                <div className="flex items-center gap-1.5 text-[13.5px] font-semibold text-white">
                  <MapPin className="h-3.5 w-3.5 text-[#A9BCE1]" />
                  <span>{location.city}</span>
                </div>
                <p className="text-[11px] text-white/55">{location.country}</p>
              </div>
              <button
                type="button"
                onClick={() => void fetchWeather(location)}
                className="cursor-pointer rounded-full border border-white/12 bg-white/[0.06] p-1.5 text-white/65 hover:bg-white/15 hover:text-white"
                title="Refresh live weather"
              >
                <RefreshCw className={`h-3.5 w-3.5 ${loadingWeather ? 'animate-spin' : ''}`} />
              </button>
            </div>

            <div className="mt-3 flex items-center justify-between rounded-[14px] border border-white/10 bg-white/[0.04] p-3">
              <div className="flex items-center gap-2.5">
                <WeatherIcon
                  code={weather?.weatherCode ?? 0}
                  className="h-7 w-7 text-[#FFDA66]"
                />
                <div>
                  <p className="text-[22px] font-semibold leading-none text-white tabular-nums">
                    {displayTemp}°C
                  </p>
                  <p className="mt-1 text-[11px] text-white/60">
                    {weather ? weatherCodeLabel(weather.weatherCode) : 'Live API'}
                  </p>
                </div>
              </div>
              <div className="space-y-1 text-right text-[11px] text-white/65">
                <p>Feels {weather?.feelsLikeC ?? displayTemp}°C</p>
                <p className="inline-flex items-center gap-1">
                  <Droplets className="h-3 w-3 text-[#A9BCE1]" />
                  {weather?.humidity ?? '--'}%
                </p>
                <p className="ml-2 inline-flex items-center gap-1">
                  <Wind className="h-3 w-3 text-white/50" />
                  {weather?.windKmh ?? '--'} km/h
                </p>
              </div>
            </div>

            <div className="mt-3 flex items-center gap-1.5">
              <div className="relative flex-1">
                <input
                  type="text"
                  value={cityQuery}
                  onChange={(e) => setCityQuery(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') void handleCitySearch();
                  }}
                  placeholder="Change city (e.g. Mumbai, Yerevan)"
                  className="w-full rounded-[10px] border border-white/15 bg-black/30 px-2.5 py-1.5 pr-7 text-[11.5px] text-white placeholder-white/40 outline-none focus:border-[#A9BCE1]/60"
                />
                <Search className="absolute right-2 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-white/40" />
              </div>
              <button
                type="button"
                onClick={() => void handleCitySearch()}
                disabled={searchingCity || !cityQuery.trim()}
                className="cursor-pointer rounded-[10px] border border-[#A9BCE1]/35 bg-[#A9BCE1]/20 px-2.5 py-1.5 text-[11.5px] font-medium text-white hover:bg-[#A9BCE1]/30 disabled:opacity-45"
              >
                {searchingCity ? '…' : 'Set'}
              </button>
            </div>
            <p className="mt-2 text-[10px] text-white/40">
              Live data via Open-Meteo &amp; AlAdhan API (no key needed)
            </p>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
