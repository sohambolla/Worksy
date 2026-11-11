import React, { useState, useEffect } from 'react';
import { GlareButton } from '../../components/GlareButton';
import { DatePicker } from '../../components/DatePicker';
import { ModalPortal } from '../../components/ModalPortal';
import {
  CalendarCheck2,
  AlertTriangle,
  Bell,
  CheckCircle,
  ChevronLeft,
  ChevronRight,
  TrendingUp,
} from 'lucide-react';
import {
  attendanceApi,
  leaveApi,
  flagApi,
  User as UserType,
  AttendanceRecord,
  LeaveBalance,
  AttendanceFlag,
} from '../../api/client';
import { useToast } from '../../components/Toast';
import { EmployeePage } from '../../utils/lastPage';
import {
  CALENDAR_MARKER_STYLES,
  getCalendarMarker,
} from '../../utils/calendarHolidays';

const formatAttendanceTimestamp = (timestamp?: string) => {
  if (!timestamp) return 'Time unavailable';
  const date = new Date(timestamp);
  if (Number.isNaN(date.getTime())) return 'Time unavailable';
  return new Intl.DateTimeFormat('en-IN', {
    day: '2-digit',
    month: '2-digit',
    year: 'numeric',
    hour: 'numeric',
    minute: '2-digit',
    second: '2-digit',
    hour12: true,
  }).format(date).replace(/\b(AM|PM)\b/g, (period) => period.toLowerCase());
};

interface EmployeePortalProps {
  user: UserType;
  initialTab?: EmployeePage;
  onTabChange?: (tab: EmployeePage) => void;
  onResolvedNotificationCount?: (count: number) => void;
}

export const EmployeePortalView: React.FC<EmployeePortalProps> = ({ user, initialTab = 'calendar', onTabChange, onResolvedNotificationCount }) => {
  const employeeId = user.employee_id;
  const [localTab, setLocalTab] = useState<EmployeePage>(initialTab);
  const activeTab = onTabChange ? initialTab : localTab;
  const [selectedAttendance, setSelectedAttendance] = useState<AttendanceRecord | null>(null);
  const changeTab = (tab: EmployeePage) => {
    if (!onTabChange) setLocalTab(tab);
    onTabChange?.(tab);
  };

  // Month navigation
  const [currentYear, setCurrentYear] = useState<number>(new Date().getFullYear());
  const [currentMonth, setCurrentMonth] = useState<number>(new Date().getMonth() + 1);

  // Data states
  const [attendanceRecords, setAttendanceRecords] = useState<AttendanceRecord[]>([]);
  const [stats, setStats] = useState({ present: 0, paid_leave: 0, on_site: 0, absent: 0, half_day: 0, holiday: 0 });
  const [leaveBalance, setLeaveBalance] = useState<LeaveBalance | null>(null);
  const [myFlags, setMyFlags] = useState<AttendanceFlag[]>([]);
  const notificationReadKey = employeeId ? `worksy_read_resolved_flags_${employeeId}` : null;
  const [readResolvedFlagIds, setReadResolvedFlagIds] = useState<number[]>(() => {
    if (!employeeId || typeof localStorage === 'undefined') return [];
    try {
      const saved = JSON.parse(localStorage.getItem(`worksy_read_resolved_flags_${employeeId}`) || '[]');
      return Array.isArray(saved) ? saved.filter((id): id is number => Number.isInteger(id)) : [];
    } catch {
      return [];
    }
  });
  const [loading, setLoading] = useState(true);

  // Flag Discrepancy Modal
  const [showFlagModal, setShowFlagModal] = useState(false);
  const [flagDate, setFlagDate] = useState(new Date().toISOString().split('T')[0]);
  const [flagReason, setFlagReason] = useState('');
  const [submittingFlag, setSubmittingFlag] = useState(false);

  const { showToast } = useToast();

  useEffect(() => {
    if (employeeId) {
      loadEmployeeData();
    }
  }, [employeeId, currentYear, currentMonth]);

  useEffect(() => {
    if (!employeeId) return;
    const refreshFlags = async () => {
      try {
        setMyFlags(await flagApi.getMyFlags());
      } catch {
        // Keep the last loaded requests visible if a background refresh fails.
      }
    };
    const interval = window.setInterval(refreshFlags, 30000);
    return () => window.clearInterval(interval);
  }, [employeeId]);

  const resolvedFlags = myFlags.filter((flag) => flag.status === 'RESOLVED');
  const resolvedFlagIds = resolvedFlags.map((flag) => flag.id);
  const resolvedFlagKey = resolvedFlagIds.join(',');
  const unreadNotificationCount = activeTab === 'notifications'
    ? 0
    : resolvedFlagIds.filter((id) => !readResolvedFlagIds.includes(id)).length;

  useEffect(() => {
    if (activeTab !== 'notifications' || !notificationReadKey || !resolvedFlagIds.length) return;
    const currentResolvedIds = resolvedFlagKey.split(',').map(Number);
    const nextReadIds = [...new Set([...readResolvedFlagIds, ...currentResolvedIds])];
    if (nextReadIds.length === readResolvedFlagIds.length) return;
    setReadResolvedFlagIds(nextReadIds);
    try {
      localStorage.setItem(notificationReadKey, JSON.stringify(nextReadIds));
    } catch {
      // The open tab still clears the in-memory unread badge if storage is unavailable.
    }
  }, [activeTab, notificationReadKey, readResolvedFlagIds, resolvedFlagKey]);

  useEffect(() => {
    onResolvedNotificationCount?.(unreadNotificationCount);
  }, [onResolvedNotificationCount, unreadNotificationCount]);

  const loadEmployeeData = async () => {
    if (!employeeId) return;
    setLoading(true);
    try {
      const [attData, balance, flags] = await Promise.all([
        attendanceApi.getEmployeeMonthly(employeeId, currentYear, currentMonth).catch(() => ({
          records: [],
          stats: { present: 0, paid_leave: 0, on_site: 0, absent: 0, half_day: 0, holiday: 0 },
          summary: undefined,
        })),
        leaveApi.getBalance(employeeId, currentYear).catch(() => null),
        flagApi.getMyFlags().catch(() => []),
      ]);

      const attendanceStats = attData.stats ?? attData.summary;
      setAttendanceRecords(Array.isArray(attData.records) ? attData.records : []);
      setStats({
        present: attendanceStats?.present ?? 0,
        paid_leave: attendanceStats?.paid_leave ?? 0,
        on_site: attendanceStats?.on_site ?? 0,
        absent: attendanceStats?.absent ?? 0,
        half_day: attendanceStats?.half_day ?? 0,
        holiday: attendanceStats?.holiday ?? 0,
      });
      setLeaveBalance(balance);
      setMyFlags(flags);
    } catch (err: any) {
      showToast(err.message || 'Failed to load attendance info', 'error');
    } finally {
      setLoading(false);
    }
  };

  const handlePrevMonth = () => {
    if (currentMonth === 1) {
      setCurrentMonth(12);
      setCurrentYear((y) => y - 1);
    } else {
      setCurrentMonth((m) => m - 1);
    }
  };

  const handleNextMonth = () => {
    if (currentMonth === 12) {
      setCurrentMonth(1);
      setCurrentYear((y) => y + 1);
    } else {
      setCurrentMonth((m) => m + 1);
    }
  };

  const handleFlagSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!flagReason.trim()) return;
    if (!canFlagDate(flagDate)) {
      showToast('Attendance discrepancies cannot be flagged on Sundays or standard holidays.', 'error');
      return;
    }
    setSubmittingFlag(true);

    try {
      await flagApi.submit(flagDate, flagReason.trim());
      showToast('Regularization request submitted to admin!', 'success');
      setShowFlagModal(false);
      setFlagReason('');
      loadEmployeeData();
    } catch (err: any) {
      showToast(err.message || 'Failed to submit request', 'error');
    } finally {
      setSubmittingFlag(false);
    }
  };

  const canFlagDate = (dateStr: string) => {
    const marker = getCalendarMarker(dateStr);
    const record = attendanceRecords.find((item) => item.date === dateStr);
    return marker?.kind !== 'sunday'
      && marker?.kind !== 'standard'
      && record?.status !== 'HOLIDAY';
  };

  const handleCalendarDateClick = (dateStr: string, record?: AttendanceRecord) => {
    if (record) {
      setSelectedAttendance(record);
    } else if (canFlagDate(dateStr)) {
      setFlagDate(dateStr);
      setFlagReason('');
      setShowFlagModal(true);
    }
  };

  // Build calendar days
  const daysInMonth = new Date(currentYear, currentMonth, 0).getDate();
  const firstDayOfWeek = new Date(currentYear, currentMonth - 1, 1).getDay(); // 0 is Sunday

  const recordsByDate = attendanceRecords.reduce((acc, rec) => {
    acc[rec.date] = rec;
    return acc;
  }, {} as Record<string, AttendanceRecord>);

  const monthNames = [
    'January', 'February', 'March', 'April', 'May', 'June',
    'July', 'August', 'September', 'October', 'November', 'December'
  ];

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: '1.75rem' }}>
      {/* Employee Welcome Banner */}
      <div
        className="glass-panel"
        style={{
          padding: '2rem',
          background: 'linear-gradient(135deg, rgba(99, 102, 241, 0.15) 0%, rgba(6, 182, 212, 0.08) 50%, rgba(18, 24, 38, 0.75) 100%)',
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          flexWrap: 'wrap',
          gap: '1.5rem',
        }}
      >
        <div>
          <span
            className="badge badge-resolved"
            style={{ marginBottom: '0.75rem', display: 'inline-flex' }}
          >
            Employee Workspace
          </span>
          <h2 style={{ fontSize: '1.875rem', marginBottom: '0.35rem' }}>
            Welcome, {user.employee?.full_name || user.username}
          </h2>
          <p style={{ color: 'var(--text-muted)', fontSize: '0.9375rem' }}>
            Agency:{' '}
            <strong style={{ color: 'var(--accent-cyan)' }}>
              {user.employee?.agency?.name || 'Assigned Agency'}
            </strong>{' '}
            • Entitlement:{' '}
            <strong style={{ color: '#fff' }}>
              {leaveBalance?.leaves_per_month ? `${leaveBalance.leaves_per_month} leaves/month` : '1.25 leaves/month'}
            </strong>
          </p>
        </div>

        <GlareButton
          onClick={() => {
            setFlagDate(new Date().toISOString().split('T')[0]);
            setFlagReason('');
            setShowFlagModal(true);
          }}
          className="btn btn-primary"
          style={{ boxShadow: 'var(--shadow-glow)' }}
        >
          <AlertTriangle size={16} /> Flag Attendance Discrepancy
        </GlareButton>
      </div>

      {/* Navigation Tabs */}
      <div
        style={{
          display: 'flex',
          gap: '0.5rem',
          borderBottom: '1px solid var(--border-subtle)',
          paddingBottom: '0.5rem',
        }}
      >
        <button
          onClick={() => changeTab('calendar')}
          className="btn btn-ghost"
          style={{
            borderBottom: activeTab === 'calendar' ? '2px solid var(--accent-primary)' : 'none',
            color: activeTab === 'calendar' ? 'var(--text-main)' : 'var(--text-muted)',
            borderRadius: 0,
            padding: '0.5rem 1rem',
            fontWeight: activeTab === 'calendar' ? 700 : 500,
          }}
        >
          <CalendarCheck2 size={16} /> My Attendance
        </button>
        <button
          onClick={() => changeTab('leaves')}
          className="btn btn-ghost"
          style={{
            borderBottom: activeTab === 'leaves' ? '2px solid var(--accent-primary)' : 'none',
            color: activeTab === 'leaves' ? 'var(--text-main)' : 'var(--text-muted)',
            borderRadius: 0,
            padding: '0.5rem 1rem',
            fontWeight: activeTab === 'leaves' ? 700 : 500,
          }}
        >
          <TrendingUp size={16} /> Leave Balance
        </button>
        <button
          onClick={() => changeTab('flags')}
          className="btn btn-ghost"
          style={{
            borderBottom: activeTab === 'flags' ? '2px solid var(--accent-primary)' : 'none',
            color: activeTab === 'flags' ? 'var(--text-main)' : 'var(--text-muted)',
            borderRadius: 0,
            padding: '0.5rem 1rem',
            fontWeight: activeTab === 'flags' ? 700 : 500,
          }}
        >
          <AlertTriangle size={16} /> My Regularization Claims ({myFlags.length})
        </button>
        <button
          onClick={() => changeTab('notifications')}
          className="btn btn-ghost"
          style={{
            borderBottom: activeTab === 'notifications' ? '2px solid var(--accent-primary)' : 'none',
            color: activeTab === 'notifications' ? 'var(--text-main)' : 'var(--text-muted)',
            borderRadius: 0,
            padding: '0.5rem 1rem',
            fontWeight: activeTab === 'notifications' ? 700 : 500,
          }}
        >
          <Bell size={16} /> Notifications{unreadNotificationCount > 0 ? ` (${unreadNotificationCount})` : ''}
        </button>
      </div>

      {/* Tab 1: Attendance Calendar */}
      {activeTab === 'calendar' && (
        <div style={{ display: 'flex', flexDirection: 'column', gap: '1.5rem' }}>
          {/* Quick Metrics Bar */}
          <div
            style={{
              display: 'grid',
              gridTemplateColumns: 'repeat(auto-fit, minmax(200px, 1fr))',
              gap: '1rem',
            }}
          >
            <div className="glass-panel" style={{ padding: '1.25rem' }}>
              <span style={{ fontSize: '0.75rem', color: 'var(--text-muted)', textTransform: 'uppercase' }}>
                Present Days (incl. On Site and Paid Leave)
              </span>
              <h3 style={{ fontSize: '1.75rem', color: '#34d399', marginTop: '0.25rem' }}>
                {stats.present}
              </h3>
            </div>

            <div className="glass-panel" style={{ padding: '1.25rem' }}>
              <span style={{ fontSize: '0.75rem', color: 'var(--text-muted)', textTransform: 'uppercase' }}>
                Paid Leave
              </span>
              <h3 style={{ fontSize: '1.75rem', color: '#a78bfa', marginTop: '0.25rem' }}>
                {stats.paid_leave}
              </h3>
            </div>

            <div className="glass-panel" style={{ padding: '1.25rem' }}>
              <span style={{ fontSize: '0.75rem', color: 'var(--text-muted)', textTransform: 'uppercase' }}>
                On Site
              </span>
              <h3 style={{ fontSize: '1.75rem', color: '#22d3ee', marginTop: '0.25rem' }}>
                {stats.on_site}
              </h3>
            </div>

            <div className="glass-panel" style={{ padding: '1.25rem' }}>
              <span style={{ fontSize: '0.75rem', color: 'var(--text-muted)', textTransform: 'uppercase' }}>
                Half Days
              </span>
              <h3 style={{ fontSize: '1.75rem', color: '#fbbf24', marginTop: '0.25rem' }}>
                {stats.half_day}
              </h3>
            </div>

            <div className="glass-panel" style={{ padding: '1.25rem' }}>
              <span style={{ fontSize: '0.75rem', color: 'var(--text-muted)', textTransform: 'uppercase' }}>
                Absent / Leave Days
              </span>
              <h3 style={{ fontSize: '1.75rem', color: '#fb7185', marginTop: '0.25rem' }}>
                {stats.absent}
              </h3>
            </div>

            <div className="glass-panel" style={{ padding: '1.25rem' }}>
              <span style={{ fontSize: '0.75rem', color: 'var(--text-muted)', textTransform: 'uppercase' }}>
                Holidays
              </span>
              <h3 style={{ fontSize: '1.75rem', color: '#f87171', marginTop: '0.25rem' }}>
                {stats.holiday}
              </h3>
            </div>
          </div>

          {/* Calendar Header with Controls */}
          <div
            className="glass-panel"
            style={{
              padding: '1.25rem',
              display: 'flex',
              justifyContent: 'space-between',
              alignItems: 'center',
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem' }}>
              <button onClick={handlePrevMonth} className="btn btn-ghost btn-sm">
                <ChevronLeft size={18} />
              </button>
              <h3 style={{ fontSize: '1.25rem', minWidth: '180px', textAlign: 'center' }}>
                {monthNames[currentMonth - 1]} {currentYear}
              </h3>
              <button onClick={handleNextMonth} className="btn btn-ghost btn-sm">
                <ChevronRight size={18} />
              </button>
            </div>

            {/* Calendar Legend */}
            <div style={{ display: 'flex', gap: '1rem', fontSize: '0.8125rem', flexWrap: 'wrap' }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.35rem' }}>
                <span style={{ width: '10px', height: '10px', borderRadius: '50%', background: '#10b981' }} />
                <span>Present</span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.35rem' }}>
                <span style={{ width: '10px', height: '10px', borderRadius: '50%', background: '#06b6d4' }} />
                <span>On Site</span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.35rem' }}>
                <span style={{ width: '10px', height: '10px', borderRadius: '50%', background: '#8b5cf6' }} />
                <span>Paid Leave</span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.35rem' }}>
                <span style={{ width: '10px', height: '10px', borderRadius: '50%', background: '#f59e0b' }} />
                <span>Half Day</span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.35rem' }}>
                <span style={{ width: '10px', height: '10px', borderRadius: '50%', background: '#ef4444' }} />
                <span>Holiday</span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.35rem' }}>
                <span style={{ width: '10px', height: '10px', borderRadius: '50%', background: '#ec4899' }} />
                <span>Absent</span>
              </div>
            </div>
          </div>

          {/* Calendar Grid */}
          <div className="glass-panel" style={{ padding: '1.5rem' }}>
            <div
              style={{
                display: 'grid',
                gridTemplateColumns: 'repeat(7, 1fr)',
                gap: '0.75rem',
                textAlign: 'center',
              }}
            >
              {['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'].map((d) => (
                <div
                  key={d}
                  style={{
                    fontSize: '0.75rem',
                    fontWeight: 700,
                    color: 'var(--text-main)',
                    textTransform: 'uppercase',
                    paddingBottom: '0.5rem',
                  }}
                >
                  {d}
                </div>
              ))}

              {/* Leading blank slots */}
              {Array.from({ length: firstDayOfWeek }).map((_, i) => (
                <div key={`blank-${i}`} style={{ minHeight: '80px', opacity: 0.15 }} />
              ))}

              {/* Day cells */}
              {Array.from({ length: daysInMonth }).map((_, i) => {
                const dayNum = i + 1;
                const dateStr = `${currentYear}-${String(currentMonth).padStart(2, '0')}-${String(dayNum).padStart(2, '0')}`;
                const record = recordsByDate[dateStr];
                const status = record?.status;
                const calendarMarker = getCalendarMarker(dateStr);
                const markerStyle = calendarMarker
                  ? CALENDAR_MARKER_STYLES[calendarMarker.kind]
                  : undefined;
                const tagStyle = { fontSize: '0.56rem', padding: '0.12rem 0.25rem', maxWidth: '100%', whiteSpace: 'normal' as const, textAlign: 'center' as const };

                let border = 'var(--border-subtle)';
                let bg = 'var(--bg-elevated)';
                let tag = null;

                if (status === 'PRESENT') {
                  border = 'rgba(16, 185, 129, 0.4)';
                  bg = 'rgba(16, 185, 129, 0.08)';
                  tag = <span className="badge badge-present" style={tagStyle}>Present</span>;
                } else if (status === 'ON_SITE') {
                  border = 'rgba(6, 182, 212, 0.45)';
                  bg = 'rgba(6, 182, 212, 0.1)';
                  tag = <span className="badge badge-on-site" style={tagStyle}>On Site</span>;
                } else if (status === 'PAID_LEAVE') {
                  border = 'rgba(139, 92, 246, 0.5)';
                  bg = 'rgba(139, 92, 246, 0.12)';
                  tag = <span className="badge badge-paid-leave" style={tagStyle}>Paid Leave</span>;
                } else if (status === 'HALF_DAY') {
                  border = 'rgba(245, 158, 11, 0.4)';
                  bg = 'rgba(245, 158, 11, 0.08)';
                  tag = <span className="badge badge-half-day" style={tagStyle}>Half Day</span>;
                } else if (status === 'ABSENT') {
                  border = 'rgba(236, 72, 153, 0.4)';
                  bg = 'rgba(236, 72, 153, 0.08)';
                  tag = <span className="badge badge-absent" style={tagStyle}>Absent</span>;
                } else if (status === 'HOLIDAY' || calendarMarker?.kind === 'standard') {
                  border = 'rgba(239, 68, 68, 0.45)';
                  bg = 'rgba(239, 68, 68, 0.1)';
                  tag = <span className="badge badge-holiday" style={tagStyle}>Holiday</span>;
                } else if (calendarMarker?.isNonWorkingDay && markerStyle) {
                  border = markerStyle.border;
                  bg = markerStyle.background;
                  tag = (
                    <span
                      className="badge"
                      style={{ ...tagStyle, color: markerStyle.color, background: markerStyle.background, border: `1px solid ${markerStyle.border}` }}
                    >
                      {calendarMarker.label} Holiday
                    </span>
                  );
                } else if (calendarMarker?.kind === 'optional' && markerStyle) {
                  border = markerStyle.border;
                  bg = markerStyle.background;
                  tag = (
                    <span
                      className="badge"
                      style={{ ...tagStyle, color: markerStyle.color, background: markerStyle.background, border: `1px solid ${markerStyle.border}` }}
                    >
                      Optional · Working
                    </span>
                  );
                }

                const isClickable = Boolean(record) || canFlagDate(dateStr);
                const clickTitle = record
                  ? `View attendance details for ${dateStr}`
                  : isClickable
                    ? `Flag an attendance discrepancy for ${dateStr}`
                    : `${calendarMarker?.name || 'Holiday'} — no attendance discrepancy can be flagged on this date`;

                return (
                  <div
                    key={dayNum}
                    onClick={() => handleCalendarDateClick(dateStr, record)}
                    role={isClickable ? 'button' : undefined}
                    tabIndex={isClickable ? 0 : undefined}
                    onKeyDown={isClickable ? (event) => {
                      if (event.key === 'Enter' || event.key === ' ') {
                        event.preventDefault();
                        handleCalendarDateClick(dateStr, record);
                      }
                    } : undefined}
                    style={{
                      border: `1px solid ${border}`,
                      background: bg,
                      borderRadius: 'var(--radius-md)',
                      padding: '0.625rem',
                      minHeight: '80px',
                      display: 'flex',
                      flexDirection: 'column',
                      justifyContent: 'space-between',
                      alignItems: 'flex-start',
                      cursor: isClickable ? 'pointer' : 'default',
                      transition: 'all 0.15s ease',
                    }}
                    title={clickTitle}
                  >
                    <div style={{ display: 'flex', justifyContent: 'space-between', width: '100%', alignItems: 'center' }}>
                      <span style={{ fontWeight: 600, fontSize: '0.875rem' }}>{dayNum}</span>
                      {tag}
                    </div>

                    {record?.remarks && (
                      <span
                        style={{
                          fontSize: '0.65rem',
                          color: 'var(--text-dim)',
                          textAlign: 'left',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                          width: '100%',
                        }}
                      >
                        {record.remarks}
                      </span>
                    )}

                    <span style={{ fontSize: '0.65rem', color: 'var(--text-dim)', opacity: 0.6 }}>
                      {record ? 'Click for attendance details' : isClickable ? 'Click to flag' : '—'}
                    </span>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      )}

      {/* Tab 2: Leave Balance */}
      {activeTab === 'leaves' && (
        <div style={{ display: 'flex', flexDirection: 'column', gap: '1.5rem' }}>
          {leaveBalance ? (
            <>
            <div
              style={{
                display: 'grid',
                gridTemplateColumns: 'repeat(auto-fit, minmax(280px, 1fr))',
                gap: '1.25rem',
              }}
            >
              {/* Net Balance Hero Card */}
              <div
                className="glass-panel"
                style={{
                  padding: '2rem',
                  display: 'flex',
                  flexDirection: 'column',
                  justifyContent: 'space-between',
                  background: 'linear-gradient(135deg, rgba(16, 185, 129, 0.15) 0%, rgba(6, 182, 212, 0.08) 100%)',
                }}
              >
                <div>
                  <span style={{ fontSize: '0.8125rem', color: 'var(--text-muted)', fontWeight: 600, textTransform: 'uppercase' }}>
                    Available Leave Balance
                  </span>
                  <h3 style={{ fontSize: '3rem', color: '#34d399', margin: '0.5rem 0' }}>
                    {(leaveBalance.balance ?? (leaveBalance as any).available_balance ?? 0).toFixed(2)}
                  </h3>
                  <p style={{ fontSize: '0.875rem', color: 'var(--text-muted)' }}>
                    Days remaining for Year {currentYear}
                  </p>
                </div>

                <div
                  style={{
                    padding: '0.75rem',
                    borderRadius: 'var(--radius-md)',
                    background: 'rgba(0, 0, 0, 0.2)',
                    fontSize: '0.8125rem',
                    color: 'var(--text-dim)',
                    marginTop: '1.5rem',
                  }}
                >
                  Calculated automatically based on your joining date ({leaveBalance.date_of_joining || 'N/A'}) and your agency's monthly accrual rate.
                </div>
              </div>

              {/* Breakdown Matrix */}
              <div className="glass-panel" style={{ padding: '2rem' }}>
                <h3 style={{ fontSize: '1.125rem', marginBottom: '1.25rem' }}>Leave Balance Breakdown</h3>

                <div style={{ display: 'flex', flexDirection: 'column', gap: '1rem' }}>
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                    <span style={{ fontSize: '0.875rem', color: 'var(--text-muted)' }}>
                      Monthly Accrual Rate
                    </span>
                    <strong style={{ color: 'var(--accent-cyan)' }}>
                      +{leaveBalance.leaves_per_month ?? 1.25} days / month
                    </strong>
                  </div>

                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                    <span style={{ fontSize: '0.875rem', color: 'var(--text-muted)' }}>
                      Total Accrued (Year {currentYear})
                    </span>
                    <strong style={{ color: '#fff' }}>
                      +{(leaveBalance.total_accrued ?? 0).toFixed(2)} days
                    </strong>
                  </div>

                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                    <span style={{ fontSize: '0.875rem', color: 'var(--text-muted)' }}>
                      Carry Forward from Past Year
                    </span>
                    <strong style={{ color: '#fff' }}>
                      +{(leaveBalance.carry_forward ?? 0).toFixed(2)} days
                    </strong>
                  </div>

                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                    <span style={{ fontSize: '0.875rem', color: 'var(--text-muted)' }}>
                      Admin Adjustments / Compensatory
                    </span>
                    <strong style={{ color: (leaveBalance.manual_adjustments ?? (leaveBalance as any).total_adjustments ?? 0) >= 0 ? '#34d399' : '#fb7185' }}>
                      {(leaveBalance.manual_adjustments ?? (leaveBalance as any).total_adjustments ?? 0) >= 0 ? `+${(leaveBalance.manual_adjustments ?? (leaveBalance as any).total_adjustments ?? 0).toFixed(2)}` : (leaveBalance.manual_adjustments ?? (leaveBalance as any).total_adjustments ?? 0).toFixed(2)} days
                    </strong>
                  </div>

                  <div style={{ height: '1px', background: 'var(--border-subtle)', margin: '0.25rem 0' }} />

                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                    <span style={{ fontSize: '0.875rem', color: '#fb7185' }}>
                      Leaves Consumed / Deducted
                    </span>
                    <strong style={{ color: '#fb7185' }}>
                      -{(leaveBalance.leaves_taken ?? (leaveBalance as any).total_deducted ?? 0).toFixed(2)} days
                    </strong>
                  </div>
                </div>
              </div>
            </div>
            {(leaveBalance.transactions?.length || 0) > 0 && (
              <div className="glass-panel" style={{ padding: '1.5rem' }}>
                <h3 style={{ fontSize: '1.125rem', marginBottom: '1rem' }}>Leave History</h3>
                <div className="data-table-wrapper" style={{ maxHeight: '360px', overflow: 'auto' }}>
                  <table className="data-table" style={{ minWidth: '620px' }}>
                    <thead>
                      <tr>
                        <th>Date</th>
                        <th>Activity</th>
                        <th>Details</th>
                        <th style={{ textAlign: 'right' }}>Change</th>
                      </tr>
                    </thead>
                    <tbody>
                      {[...(leaveBalance.transactions || [])]
                        .sort((left, right) => right.date.localeCompare(left.date) || right.id - left.id)
                        .map((transaction) => {
                          const activity = transaction.type === 'OPENING_BALANCE'
                            ? 'Opening balance imported'
                            : transaction.type === 'ACCRUAL'
                              ? 'Leave accrued'
                              : transaction.type === 'DEDUCTION'
                                ? 'Leave used'
                                : transaction.type === 'CARRY_FORWARD'
                                  ? 'Leave carried forward'
                                  : 'Balance adjustment';
                          return (
                            <tr key={transaction.id}>
                              <td>{transaction.date}</td>
                              <td style={{ fontWeight: 600 }}>{activity}</td>
                              <td style={{ color: 'var(--text-muted)' }}>{transaction.remarks || '—'}</td>
                              <td style={{ textAlign: 'right', fontWeight: 600, color: transaction.amount >= 0 ? '#34d399' : '#fb7185' }}>
                                {transaction.amount >= 0 ? '+' : '−'}{Math.abs(transaction.amount).toFixed(2)} days
                              </td>
                            </tr>
                          );
                        })}
                    </tbody>
                  </table>
                </div>
              </div>
            )}
            </>
          ) : (
            <div className="glass-panel" style={{ padding: '3rem', textAlign: 'center', color: 'var(--text-dim)' }}>
              {loading ? 'Fetching leave balances...' : 'No leave balance record found.'}
            </div>
          )}
        </div>
      )}

      {/* Tab 3: Regularization Claims */}
      {activeTab === 'flags' && (
        <div style={{ display: 'flex', flexDirection: 'column', gap: '1.25rem' }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <h3 style={{ fontSize: '1.25rem' }}>My Attendance Regularization Claims</h3>
            <GlareButton
              onClick={() => {
                setFlagDate(new Date().toISOString().split('T')[0]);
                setFlagReason('');
                setShowFlagModal(true);
              }}
              className="btn btn-primary btn-sm"
            >
              + Submit New Claim
            </GlareButton>
          </div>

          {myFlags.length > 0 ? (
            myFlags.map((flag) => {
              const badgeClass =
                flag.status === 'OPEN'
                  ? 'badge-open'
                  : flag.status === 'UNDER_REVIEW'
                  ? 'badge-review'
                  : 'badge-resolved';

              return (
                <div
                  key={flag.id}
                  className="glass-panel"
                  style={{
                    padding: '1.25rem',
                    display: 'flex',
                    justifyContent: 'space-between',
                    alignItems: 'center',
                    flexWrap: 'wrap',
                    gap: '1rem',
                  }}
                >
                  <div>
                    <div style={{ display: 'flex', alignItems: 'center', gap: '0.75rem', marginBottom: '0.35rem' }}>
                      <span className={`badge ${badgeClass}`}>{flag.status.replace('_', ' ')}</span>
                      <span style={{ fontWeight: 600, color: 'var(--accent-cyan)' }}>
                        Date: {flag.date}
                      </span>
                    </div>

                    <p style={{ color: 'var(--text-main)', fontSize: '0.875rem' }}>
                      "{flag.reason}"
                    </p>

                    {flag.resolution_note && (
                      <div
                        style={{
                          marginTop: '0.5rem',
                          padding: '0.5rem 0.75rem',
                          borderRadius: 'var(--radius-sm)',
                          background: 'rgba(16, 185, 129, 0.1)',
                          border: '1px solid rgba(16, 185, 129, 0.25)',
                          fontSize: '0.8125rem',
                          color: '#34d399',
                        }}
                      >
                        <strong>Admin Note:</strong> {flag.resolution_note}
                      </div>
                    )}
                  </div>

                  <span style={{ fontSize: '0.75rem', color: 'var(--text-dim)' }}>
                    Submitted {new Date(flag.created_at).toLocaleDateString()}
                  </span>
                </div>
              );
            })
          ) : (
            <div className="glass-panel" style={{ padding: '3rem', textAlign: 'center', color: 'var(--text-dim)' }}>
              No regularization claims submitted yet. If you have an attendance discrepancy, click "+ Submit New Claim".
            </div>
          )}
        </div>
      )}

      {activeTab === 'notifications' && (
        <section style={{ display: 'flex', flexDirection: 'column', gap: '1rem' }} aria-labelledby="employee-notifications-title">
          <div>
            <h3 id="employee-notifications-title" style={{ fontSize: '1.25rem' }}>Notifications</h3>
            <p style={{ color: 'var(--text-muted)', fontSize: '0.875rem' }}>
              Updates when an administrator resolves your attendance requests.
            </p>
          </div>
          {resolvedFlags.length > 0 ? resolvedFlags.map((flag) => (
            <article key={flag.id} className="glass-panel" style={{ padding: '1.1rem 1.25rem', display: 'flex', gap: '0.9rem', alignItems: 'flex-start' }}>
              <span style={{ color: 'var(--accent-emerald)', marginTop: '0.1rem' }}><CheckCircle size={19} /></span>
              <div style={{ flex: 1, minWidth: 0 }}>
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: '0.75rem', flexWrap: 'wrap' }}>
                  <strong>Attendance request resolved</strong>
                  <span style={{ color: 'var(--text-dim)', fontSize: '0.75rem' }}>
                    {flag.resolved_at ? new Date(flag.resolved_at).toLocaleString() : 'Recently resolved'}
                  </span>
                </div>
                <p style={{ color: 'var(--text-muted)', fontSize: '0.82rem', marginTop: '0.35rem' }}>
                  Request for {new Date(`${flag.date}T00:00:00`).toLocaleDateString()} — {flag.reason}
                </p>
                {flag.resolution_note && (
                  <p style={{ color: 'var(--text-main)', fontSize: '0.85rem', marginTop: '0.45rem' }}>
                    <strong>Admin update:</strong> {flag.resolution_note}
                  </p>
                )}
                {flag.resolved_by && (
                  <p style={{ color: 'var(--text-dim)', fontSize: '0.75rem', marginTop: '0.35rem' }}>
                    Resolved by {flag.resolved_by}
                  </p>
                )}
              </div>
            </article>
          )) : (
            <div className="glass-panel" style={{ padding: '2.5rem', textAlign: 'center', color: 'var(--text-dim)' }}>
              <Bell size={25} style={{ marginBottom: '0.6rem', opacity: 0.65 }} />
              <p>No request updates yet. Resolved attendance requests will appear here.</p>
            </div>
          )}
        </section>
      )}

      {selectedAttendance && (
        <ModalPortal onMouseDown={(event) => {
          if (event.target === event.currentTarget) setSelectedAttendance(null);
        }}>
          <div className="modal-content" style={{ maxWidth: '440px' }} role="dialog" aria-modal="true" aria-labelledby="attendance-details-title">
            <div className="modal-header">
              <div>
                <h3 id="attendance-details-title" style={{ fontSize: '1.125rem' }}>Attendance Details</h3>
                <p style={{ color: 'var(--text-muted)', fontSize: '0.8rem', marginTop: '0.2rem' }}>
                  {new Date(`${selectedAttendance.date}T00:00:00`).toLocaleDateString()}
                </p>
              </div>
            </div>
            <div className="modal-body attendance-detail-list">
              <div className="attendance-detail-row"><span>Status:</span><strong>{selectedAttendance.status}</strong></div>
              <div className="attendance-detail-row"><span>Marked at:</span><strong>{formatAttendanceTimestamp(selectedAttendance.updated_at || selectedAttendance.created_at)}</strong></div>
              <div className="attendance-detail-row"><span>Marked by:</span><strong>{selectedAttendance.marked_by || 'Administrator'}</strong></div>
              {selectedAttendance.remarks && <div className="attendance-detail-row"><span>Note:</span><strong>{selectedAttendance.remarks}</strong></div>}
            </div>
            <div className="modal-footer" style={{ justifyContent: 'space-between' }}>
              {canFlagDate(selectedAttendance.date) ? (
                <button type="button" className="btn btn-ghost" onClick={() => {
                  const date = selectedAttendance.date;
                  setSelectedAttendance(null);
                  setFlagDate(date);
                  setFlagReason('');
                  setShowFlagModal(true);
                }}><AlertTriangle size={15} /> Flag discrepancy</button>
              ) : <span />}
              <button type="button" className="btn btn-secondary" onClick={() => setSelectedAttendance(null)}>Close</button>
            </div>
          </div>
        </ModalPortal>
      )}

      {/* Flag Discrepancy Modal */}
      {showFlagModal && (
        <ModalPortal>
          <div className="modal-content" style={{ maxWidth: '480px' }}>
            <div className="modal-header">
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.625rem' }}>
                <div
                  style={{
                    width: '36px',
                    height: '36px',
                    borderRadius: '8px',
                    background: 'rgba(244, 63, 94, 0.15)',
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    color: 'var(--accent-rose)',
                  }}
                >
                  <AlertTriangle size={20} />
                </div>
                <div>
                  <h3 style={{ fontSize: '1.125rem' }}>Flag Attendance Discrepancy</h3>
                  <p style={{ fontSize: '0.8125rem', color: 'var(--text-muted)' }}>
                    Request regularization for an inaccurate attendance record
                  </p>
                </div>
              </div>
            </div>

            <form onSubmit={handleFlagSubmit}>
              <div className="modal-body">
                <div className="form-group">
                  <label className="form-label">Date Affected *</label>
                  <DatePicker
                    className="form-control"
                    value={flagDate}
                    onChange={setFlagDate}
                    required
                    ariaLabel="Date affected"
                  />
                </div>

                <div className="form-group" style={{ marginBottom: 0 }}>
                  <label className="form-label">Reason / Explanation *</label>
                  <textarea
                    className="form-control"
                    rows={4}
                    placeholder="e.g. I was on site client meeting from 10 AM to 6 PM, but biometric marked absent. Please regularize."
                    value={flagReason}
                    onChange={(e) => setFlagReason(e.target.value)}
                    required
                  />
                </div>
              </div>

              <div className="modal-footer">
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={() => setShowFlagModal(false)}
                  disabled={submittingFlag}
                >
                  Cancel
                </button>
                <GlareButton type="submit" className="btn btn-primary" disabled={submittingFlag}>
                  {submittingFlag ? 'Submitting...' : 'Send Request'}
                </GlareButton>
              </div>
            </form>
          </div>
        </ModalPortal>
      )}
    </div>
  );
};
