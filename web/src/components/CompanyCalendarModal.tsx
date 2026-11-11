import React, { useEffect, useMemo, useState } from 'react';
import { ModalPortal } from './ModalPortal';
import {
  CalendarDays,
  ChevronLeft,
  ChevronRight,
  Search,
  Users,
  X,
} from 'lucide-react';
import {
  AttendanceByDateRecord,
  AttendanceByDateResponse,
  AttendanceStatus,
  Employee,
  attendanceApi,
} from '../api/client';
import {
  CALENDAR_MARKER_STYLES,
  getCalendarMarker,
} from '../utils/calendarHolidays';

type EmployeeFilter = 'ALL' | 'PRESENT' | 'ABSENT' | 'OTHER' | 'UNMARKED';
const EMPTY_RECORDS: AttendanceByDateRecord[] = [];

const FILTERS: { id: EmployeeFilter; label: string }[] = [
  { id: 'ALL', label: 'Everyone' },
  { id: 'PRESENT', label: 'Present' },
  { id: 'ABSENT', label: 'Absent' },
  { id: 'OTHER', label: 'Other' },
  { id: 'UNMARKED', label: 'Unmarked' },
];

const STATUS_STYLES: Record<AttendanceStatus, { label: string; color: string; background: string }> = {
  PRESENT: { label: 'Present', color: '#34d399', background: 'rgba(16, 185, 129, 0.14)' },
  ON_SITE: { label: 'On Site', color: '#22d3ee', background: 'rgba(6, 182, 212, 0.14)' },
  PAID_LEAVE: { label: 'Paid Leave', color: '#c4b5fd', background: 'rgba(139, 92, 246, 0.16)' },
  ABSENT: { label: 'Absent', color: '#f472b6', background: 'rgba(236, 72, 153, 0.15)' },
  HALF_DAY: { label: 'Half Day', color: '#fbbf24', background: 'rgba(245, 158, 11, 0.15)' },
  HOLIDAY: { label: 'Holiday', color: '#f87171', background: 'rgba(239, 68, 68, 0.15)' },
};

const UNMARKED_STYLE = {
  label: 'Not marked',
  color: 'var(--text-muted)',
  background: 'rgba(148, 163, 184, 0.12)',
};

const formatDateKey = (date: Date) =>
  `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;

const getDateFromKey = (dateKey: string) => {
  const [year, month, day] = dateKey.split('-').map(Number);
  return new Date(year, month - 1, day, 12);
};

const isPresentStatus = (status: AttendanceStatus | null) =>
  status === 'PRESENT' || status === 'ON_SITE' || status === 'PAID_LEAVE';

const matchesFilter = (record: AttendanceByDateRecord, filter: EmployeeFilter) => {
  if (filter === 'ALL') return true;
  if (filter === 'PRESENT') return isPresentStatus(record.status);
  if (filter === 'ABSENT') return record.status === 'ABSENT';
  if (filter === 'OTHER') return record.status === 'HALF_DAY' || record.status === 'HOLIDAY';
  return record.status === null;
};

interface CompanyCalendarModalProps {
  employees: Employee[];
  onClose: () => void;
}

export const CompanyCalendarModal: React.FC<CompanyCalendarModalProps> = ({ employees, onClose }) => {
  const [initialDate] = useState(() => {
    const now = new Date();
    return { key: formatDateKey(now), year: now.getFullYear(), month: now.getMonth() + 1 };
  });
  const todayKey = initialDate.key;
  const [visibleMonth, setVisibleMonth] = useState(() => ({ year: initialDate.year, month: initialDate.month }));
  const [selectedDate, setSelectedDate] = useState(todayKey);
  const [monthSummary, setMonthSummary] = useState<Awaited<ReturnType<typeof attendanceApi.getMonthSummary>> | null>(null);
  const [daySummary, setDaySummary] = useState<AttendanceByDateResponse | null>(null);
  const [monthError, setMonthError] = useState<{ key: string; message: string } | null>(null);
  const [dayError, setDayError] = useState<{ date: string; message: string } | null>(null);
  const [refreshMonth, setRefreshMonth] = useState(0);
  const [refreshDay, setRefreshDay] = useState(0);
  const [employeeFilter, setEmployeeFilter] = useState<EmployeeFilter>('ALL');
  const [search, setSearch] = useState('');

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [onClose]);

  useEffect(() => {
    let active = true;
    attendanceApi.getMonthSummary(visibleMonth.year, visibleMonth.month)
      .then((summary) => {
        if (active) {
          setMonthSummary(summary);
          setMonthError(null);
        }
      })
      .catch((error: unknown) => {
        if (active) {
          setMonthError({
            key: `${visibleMonth.year}-${visibleMonth.month}`,
            message: error instanceof Error ? error.message : 'Could not load this month.',
          });
        }
      });
    return () => { active = false; };
  }, [visibleMonth, refreshMonth]);

  useEffect(() => {
    let active = true;
    attendanceApi.getByDate(selectedDate)
      .then((summary) => {
        if (active) {
          setDaySummary(summary);
          setDayError(null);
        }
      })
      .catch((error: unknown) => {
        if (active) {
          setDayError({
            date: selectedDate,
            message: error instanceof Error ? error.message : 'Could not load attendance for this date.',
          });
        }
      });
    return () => { active = false; };
  }, [selectedDate, refreshDay]);

  const daysInMonth = new Date(visibleMonth.year, visibleMonth.month, 0).getDate();
  const firstDayOfWeek = new Date(visibleMonth.year, visibleMonth.month - 1, 1).getDay();
  const monthTitle = new Intl.DateTimeFormat('en-US', {
    month: 'long',
    year: 'numeric',
  }).format(new Date(visibleMonth.year, visibleMonth.month - 1, 1, 12));
  const selectedDateTitle = new Intl.DateTimeFormat('en-US', {
    weekday: 'long',
    month: 'long',
    day: 'numeric',
    year: 'numeric',
  }).format(getDateFromKey(selectedDate));
  const monthKey = `${visibleMonth.year}-${visibleMonth.month}`;
  const monthLoading = !monthSummary
    || monthSummary.year !== visibleMonth.year
    || monthSummary.month !== visibleMonth.month;
  const monthErrorMessage = monthError?.key === monthKey ? monthError.message : '';
  const dayLoading = daySummary?.date !== selectedDate && dayError?.date !== selectedDate;
  const dayErrorMessage = dayError?.date === selectedDate ? dayError.message : '';

  const employeeById = useMemo(() => new Map(employees.map((employee) => [employee.id, employee])), [employees]);
  const daySummaryByDate = useMemo(
    () => new Map((monthSummary?.days ?? []).map((day) => [day.date, day])),
    [monthSummary],
  );
  const selectedRecords = daySummary?.date === selectedDate ? daySummary.records : EMPTY_RECORDS;
  const counts = useMemo(() => ({
    present: selectedRecords.filter((record) => isPresentStatus(record.status)).length,
    absent: selectedRecords.filter((record) => record.status === 'ABSENT').length,
    onSite: selectedRecords.filter((record) => record.status === 'ON_SITE').length,
    paidLeave: selectedRecords.filter((record) => record.status === 'PAID_LEAVE').length,
    halfDay: selectedRecords.filter((record) => record.status === 'HALF_DAY').length,
    holiday: selectedRecords.filter((record) => record.status === 'HOLIDAY').length,
    unmarked: selectedRecords.filter((record) => record.status === null).length,
  }), [selectedRecords]);
  const filteredRecords = useMemo(() => {
    const query = search.trim().toLocaleLowerCase();
    return selectedRecords.filter((record) => {
      if (!matchesFilter(record, employeeFilter)) return false;
      if (!query) return true;
      const employee = employeeById.get(record.employee_id);
      return [record.employee_name, record.agency_name, employee?.email, employee?.phone]
        .some((value) => value?.toLocaleLowerCase().includes(query));
    });
  }, [employeeById, employeeFilter, search, selectedRecords]);

  const changeMonth = (offset: number) => {
    const nextMonth = new Date(visibleMonth.year, visibleMonth.month - 1 + offset, 1, 12);
    const nextDate = formatDateKey(nextMonth);
    setVisibleMonth({ year: nextMonth.getFullYear(), month: nextMonth.getMonth() + 1 });
    setSelectedDate(nextDate);
    setEmployeeFilter('ALL');
    setSearch('');
  };

  const goToToday = () => {
    const now = new Date();
    setVisibleMonth({ year: now.getFullYear(), month: now.getMonth() + 1 });
    setSelectedDate(formatDateKey(now));
    setEmployeeFilter('ALL');
    setSearch('');
  };

  const cellCount = firstDayOfWeek + daysInMonth;
  const trailingCellCount = (7 - (cellCount % 7)) % 7;

  return (
    <ModalPortal
      className="company-calendar-overlay"
      onMouseDown={(event) => { if (event.target === event.currentTarget) onClose(); }}
    >
      <section
        className="modal-content company-calendar-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="calendar-title"
        onMouseDown={(event) => event.stopPropagation()}
      >
        <header className="company-calendar-header">
          <div className="company-calendar-heading">
            <div className="company-calendar-icon"><CalendarDays size={21} /></div>
            <div>
              <h2 id="calendar-title">Calendar</h2>
              <p>Company holidays and daily attendance at a glance</p>
            </div>
          </div>
          <button type="button" className="btn btn-ghost btn-icon" aria-label="Close company calendar" onClick={onClose}>
            <X size={20} />
          </button>
        </header>

        <div className="company-calendar-content">
          <section className="company-calendar-month-panel" aria-label="Monthly attendance calendar">
            <div className="company-calendar-month-toolbar">
              <div>
                <div className="company-calendar-eyebrow">ATTENDANCE OVERVIEW</div>
                <h3>{monthTitle}</h3>
              </div>
              <div className="company-calendar-month-actions">
                <button type="button" className="btn btn-secondary btn-sm" onClick={goToToday}>Today</button>
                <button type="button" className="btn btn-ghost btn-icon" aria-label="Previous month" onClick={() => changeMonth(-1)}>
                  <ChevronLeft size={19} />
                </button>
                <button type="button" className="btn btn-ghost btn-icon" aria-label="Next month" onClick={() => changeMonth(1)}>
                  <ChevronRight size={19} />
                </button>
              </div>
            </div>

            <div className="company-calendar-weekdays" aria-hidden="true">
              {['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'].map((day) => <span key={day}>{day}</span>)}
            </div>
            <div className="company-calendar-grid">
              {Array.from({ length: firstDayOfWeek }, (_, index) => (
                <div key={`leading-${index}`} className="company-calendar-empty" aria-hidden="true" />
              ))}
              {Array.from({ length: daysInMonth }, (_, index) => {
                const day = index + 1;
                const dateKey = `${visibleMonth.year}-${String(visibleMonth.month).padStart(2, '0')}-${String(day).padStart(2, '0')}`;
                const marker = getCalendarMarker(dateKey);
                const markerStyle = marker ? CALENDAR_MARKER_STYLES[marker.kind] : undefined;
                const summary = daySummaryByDate.get(dateKey);
                const isSelected = dateKey === selectedDate;
                const isToday = dateKey === todayKey;
                const cellTitle = [
                  new Intl.DateTimeFormat('en-US', { weekday: 'long', month: 'long', day: 'numeric' }).format(getDateFromKey(dateKey)),
                  marker?.name,
                  summary ? `${summary.present} present · ${summary.absent} absent` : undefined,
                ].filter(Boolean).join(' — ');
                return (
                  <button
                    key={dateKey}
                    type="button"
                    className={`company-calendar-day${isSelected ? ' is-selected' : ''}${isToday ? ' is-today' : ''}`}
                    style={markerStyle ? { '--calendar-marker-bg': markerStyle.background } as React.CSSProperties : undefined}
                    aria-label={cellTitle}
                    aria-pressed={isSelected}
                    title={cellTitle}
                    onClick={() => {
                      setSelectedDate(dateKey);
                      setEmployeeFilter('ALL');
                      setSearch('');
                    }}
                  >
                    <span className="company-calendar-day-number">{day}</span>
                    {marker && markerStyle && (
                      <span
                        className="company-calendar-marker"
                        style={{ color: markerStyle.color, borderColor: markerStyle.border, background: markerStyle.background }}
                      >
                        {marker.label}
                      </span>
                    )}
                    {monthLoading ? (
                      <span className="company-calendar-day-counts is-loading">Loading</span>
                    ) : summary && (summary.marked > 0 || summary.total > 0) ? (
                      <span className="company-calendar-day-counts">
                        <span style={{ color: '#34d399' }}>P {summary.present}</span>
                        <span style={{ color: '#f472b6' }}>A {summary.absent}</span>
                      </span>
                    ) : (
                      <span className="company-calendar-day-counts is-empty">No records</span>
                    )}
                  </button>
                );
              })}
              {Array.from({ length: trailingCellCount }, (_, index) => (
                <div key={`trailing-${index}`} className="company-calendar-empty" aria-hidden="true" />
              ))}
            </div>

            {monthErrorMessage && (
              <div className="company-calendar-error" role="alert">
                <span>{monthErrorMessage}</span>
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  onClick={() => {
                    setMonthError(null);
                    setRefreshMonth((value) => value + 1);
                  }}
                >
                  Retry month
                </button>
              </div>
            )}

            <div className="company-calendar-legend">
              {[
                { kind: 'standard' as const, label: 'Company holiday' },
                { kind: 'sunday' as const, label: 'Sunday' },
                { kind: 'second-saturday' as const, label: '2nd Saturday' },
                { kind: 'fourth-saturday' as const, label: '4th Saturday' },
                { kind: 'optional' as const, label: 'Optional · working day' },
              ].map((item) => {
                const style = CALENDAR_MARKER_STYLES[item.kind];
                return (
                  <span key={item.kind}>
                    <i style={{ background: style.background, borderColor: style.border }} />
                    {item.label}
                  </span>
                );
              })}
            </div>
            <p className="company-calendar-note">Click a date to see the full staff attendance list. Present includes On Site and Paid Leave.</p>
          </section>

          <section className="company-calendar-detail-panel" aria-label="Selected date attendance details">
            <div className="company-calendar-detail-heading">
              <div>
                <div className="company-calendar-eyebrow">SELECTED DAY</div>
                <h3>{selectedDateTitle}</h3>
              </div>
              <span className="company-calendar-staff-total"><Users size={15} /> {daySummary?.date === selectedDate ? daySummary.total_employees : '—'}</span>
            </div>

            {(() => {
              const marker = getCalendarMarker(selectedDate);
              if (!marker) return null;
              const style = CALENDAR_MARKER_STYLES[marker.kind];
              return (
                <div className="company-calendar-day-note" style={{ color: style.color, background: style.background, borderColor: style.border }}>
                  {marker.kind === 'standard'
                    ? `Company holiday · ${marker.name}`
                    : marker.kind === 'optional'
                    ? `Optional holiday · ${marker.name} (working day)`
                    : `${marker.name} · weekly non-working day`}
                </div>
              );
            })()}

            <div className="company-calendar-stats">
              <div className="company-calendar-stat present"><span>Present</span><strong>{dayLoading ? '—' : counts.present}</strong></div>
              <div className="company-calendar-stat absent"><span>Absent</span><strong>{dayLoading ? '—' : counts.absent}</strong></div>
              <div className="company-calendar-stat other"><span>Other</span><strong>{dayLoading ? '—' : counts.halfDay + counts.holiday}</strong></div>
              <div className="company-calendar-stat unmarked"><span>Unmarked</span><strong>{dayLoading ? '—' : counts.unmarked}</strong></div>
            </div>

            <div className="company-calendar-detail-toolbar">
              <div>
                <h4>Employee details</h4>
                <span>{dayLoading ? 'Loading attendance…' : `${filteredRecords.length} of ${selectedRecords.length} employees`}</span>
              </div>
              <div className="company-calendar-search">
                <Search size={15} />
                <input
                  aria-label="Search employees by name, agency, email, or phone"
                  placeholder="Search employees"
                  value={search}
                  onChange={(event) => setSearch(event.target.value)}
                />
              </div>
            </div>

            <div className="company-calendar-filters" role="group" aria-label="Filter employees by attendance status">
              {FILTERS.map((filter) => {
                const count = selectedRecords.filter((record) => matchesFilter(record, filter.id)).length;
                return (
                  <button
                    key={filter.id}
                    type="button"
                    className={employeeFilter === filter.id ? 'is-active' : ''}
                    onClick={() => setEmployeeFilter(filter.id)}
                  >
                    {filter.label} <span>{dayLoading ? '—' : count}</span>
                  </button>
                );
              })}
            </div>

            <div className="company-calendar-employee-list" aria-live="polite">
              {dayErrorMessage ? (
                <div className="company-calendar-empty-state" role="alert">
                  <strong>Attendance details couldn’t load.</strong>
                  <span>{dayErrorMessage}</span>
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    onClick={() => {
                      setDayError(null);
                      setRefreshDay((value) => value + 1);
                    }}
                  >
                    Retry date
                  </button>
                </div>
              ) : dayLoading ? (
                <div className="company-calendar-empty-state">Loading employee attendance…</div>
              ) : filteredRecords.length === 0 ? (
                <div className="company-calendar-empty-state">
                  <strong>{selectedRecords.length === 0 ? 'No active employees found.' : 'No employees match this view.'}</strong>
                  <span>{selectedRecords.length === 0 ? 'Add employees to see them on the company calendar.' : 'Try another filter or search term.'}</span>
                </div>
              ) : filteredRecords.map((record) => {
                const employee = employeeById.get(record.employee_id);
                const statusStyle = record.status ? STATUS_STYLES[record.status] : UNMARKED_STYLE;
                return (
                  <article key={record.employee_id} className="company-calendar-employee-row">
                    <div className="company-calendar-avatar" aria-hidden="true">
                      {record.employee_name.split(/\s+/).slice(0, 2).map((part) => part[0]).join('').toUpperCase()}
                    </div>
                    <div className="company-calendar-employee-copy">
                      <strong>{record.employee_name}</strong>
                      <span>{record.agency_name || 'No agency assigned'}</span>
                      {(employee?.phone || employee?.email) && (
                        <small>{[employee.phone, employee.email].filter(Boolean).join(' · ')}</small>
                      )}
                      {record.remarks && <small className="company-calendar-remark">Note: {record.remarks}</small>}
                    </div>
                    <span className="company-calendar-status" style={{ color: statusStyle.color, background: statusStyle.background }}>
                      {statusStyle.label}
                    </span>
                  </article>
                );
              })}
            </div>
          </section>
        </div>
      </section>
    </ModalPortal>
  );
};
