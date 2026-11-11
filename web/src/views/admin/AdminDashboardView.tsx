import React, { useEffect, useState } from 'react';
import { GlareButton } from '../../components/GlareButton';
import { CountUpValue } from '../../components/CountUpValue';
import { Magnet } from '../../components/Magnet';
import {
  Users,
  Building2,
  CalendarCheck2,
  AlertTriangle,
  UserPlus,
  CalendarDays,
  FileSpreadsheet,
  ArrowRight,
  Clock,
  CheckCircle2,
  XCircle,
  HelpCircle,
} from 'lucide-react';
import {
  employeeApi,
  agencyApi,
  attendanceApi,
  flagApi,
  Employee,
  Agency,
} from '../../api/client';
import { AdminPage } from '../../utils/lastPage';
import {
  CALENDAR_MARKER_STYLES,
  getCalendarHoliday,
  getCalendarMarker,
} from '../../utils/calendarHolidays';
import { CompanyCalendarModal } from '../../components/CompanyCalendarModal';

interface DashboardProps {
  onNavigate: (tab: AdminPage) => void;
}

export const AdminDashboardView: React.FC<DashboardProps> = ({ onNavigate }) => {
  const [employees, setEmployees] = useState<Employee[]>([]);
  const [agencies, setAgencies] = useState<Agency[]>([]);
  const [todayStats, setTodayStats] = useState({ present: 0, paid_leave: 0, on_site: 0, absent: 0, half_day: 0, holiday: 0, unmarked: 0 });
  const [flagCounts, setFlagCounts] = useState({ open: 0, under_review: 0, resolved: 0, total: 0 });
  const [loading, setLoading] = useState(true);
  const [companyCalendarOpen, setCompanyCalendarOpen] = useState(false);

  const todayStr = new Date().toISOString().split('T')[0];
  const calendarHoliday = getCalendarHoliday(todayStr);
  const calendarMarker = getCalendarMarker(todayStr);

  useEffect(() => {
    loadData();
  }, []);

  const loadData = async () => {
    setLoading(true);
    try {
      const [empList, agencyList, todayRecords, flags] = await Promise.all([
        employeeApi.getAll(),
        agencyApi.getAll(),
        attendanceApi.getByDate(todayStr).catch(() => []),
        flagApi.getCounts().catch(() => ({ open: 0, under_review: 0, resolved: 0, total: 0 })),
      ]);

      setEmployees(empList);
      setAgencies(agencyList);
      setFlagCounts(flags);

      // Compute today's attendance stats
      if (todayRecords && typeof (todayRecords as any).present === 'number') {
        const tr = todayRecords as any;
        setTodayStats({
          present: tr.present || 0,
          paid_leave: tr.paid_leave || 0,
          on_site: tr.on_site || 0,
          absent: tr.absent || 0,
          half_day: tr.half_day || 0,
          holiday: tr.holiday || 0,
          unmarked: tr.unmarked ?? Math.max(0, empList.length - ((tr.present || 0) + (tr.absent || 0) + (tr.half_day || 0) + (tr.holiday || 0))),
        });
      } else {
        const todayRecordsList: any[] = Array.isArray(todayRecords)
          ? todayRecords
          : Array.isArray((todayRecords as any)?.records)
          ? (todayRecords as any).records
          : [];
        let p = 0;
        let pl = 0;
        let os = 0;
        let a = 0;
        let hd = 0;
        let holiday = 0;
        todayRecordsList.forEach((r) => {
          if (r.status === 'PRESENT' || r.status === 'ON_SITE' || r.status === 'PAID_LEAVE') p++;
          if (r.status === 'PAID_LEAVE') pl++;
          else if (r.status === 'ON_SITE') os++;
          else if (r.status === 'ABSENT') a++;
          else if (r.status === 'HALF_DAY') hd++;
          else if (r.status === 'HOLIDAY') holiday++;
        });
        const marked = p + a + hd + holiday;
        const unmarked = Math.max(0, empList.length - marked);
        setTodayStats({ present: p, paid_leave: pl, on_site: os, absent: a, half_day: hd, holiday, unmarked });
      }
    } catch (e) {
      console.error(e);
    } finally {
      setLoading(false);
    }
  };

  const totalEmployees = employees.length;
  const regularPresent = Math.max(0, todayStats.present - todayStats.paid_leave - todayStats.on_site);
  const attendanceRate = totalEmployees > 0
    ? Math.round(((todayStats.present + todayStats.half_day * 0.5) / totalEmployees) * 100)
    : 0;

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: '1.75rem' }}>
      {/* Top Banner / Welcome */}
      <div
        className="glass-panel dashboard-hero"
        style={{
          padding: '1.5rem',
          position: 'relative',
          overflow: 'hidden',
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          flexWrap: 'wrap',
          gap: '1.25rem',
        }}
      >
        <div style={{ maxWidth: '600px' }}>
          <h2 style={{ fontSize: '1.65rem', marginBottom: '0.4rem', fontWeight: 700 }}>
            Workforce Attendance
          </h2>
          <p style={{ color: 'var(--text-muted)', fontSize: '0.9375rem' }}>
            Managing active workforce across {agencies.length} agencies. Today is{' '}
            <strong style={{ color: 'var(--text-main)' }}>
              {new Date().toLocaleDateString('en-US', {
                weekday: 'long',
                year: 'numeric',
                month: 'short',
                day: 'numeric',
              })}
            </strong>
            .
            {calendarMarker && (
              <span style={{ marginLeft: '0.4rem', color: CALENDAR_MARKER_STYLES[calendarMarker.kind].color }}>
                {calendarMarker.kind === 'standard'
                  ? `Standard holiday: ${calendarMarker.name}`
                  : calendarMarker.kind === 'optional'
                  ? `Optional holiday (working day): ${calendarMarker.name}`
                  : `${calendarMarker.name}: weekly non-working day`}
                {calendarHoliday?.kind === 'optional' && calendarMarker.kind !== 'optional'
                  ? ` · Optional holiday: ${calendarHoliday.name}`
                  : ''}
              </span>
            )}
          </p>
        </div>

        <div style={{ display: 'flex', gap: '0.75rem', flexWrap: 'wrap' }}>
          <GlareButton
            onClick={() => onNavigate('attendance')}
            className="btn btn-primary"
            style={{ boxShadow: 'var(--shadow-glow)' }}
          >
            <CalendarCheck2 size={16} /> Mark Attendance
          </GlareButton>
          <GlareButton
            type="button"
            onClick={() => setCompanyCalendarOpen(true)}
            className="btn btn-primary"
          >
            <CalendarDays size={16} /> Calendar
          </GlareButton>
          <GlareButton onClick={() => onNavigate('employees')} className="btn btn-primary">
            <UserPlus size={16} /> Add Employee
          </GlareButton>
        </div>
      </div>

      {/* Metrics Row */}
      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fit, minmax(240px, 1fr))',
          gap: '1.25rem',
        }}
      >
        {/* Total Employees */}
        <div
          className="glass-panel dashboard-stat-card"
          style={{ padding: '1.5rem', cursor: 'pointer' }}
          onClick={() => onNavigate('employees')}
        >
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', marginBottom: '1rem' }}>
            <div>
              <span style={{ fontSize: '0.8125rem', color: 'var(--text-muted)', fontWeight: 500 }}>
                Total Employees
              </span>
              <h3 style={{ fontSize: '2rem', marginTop: '0.25rem' }}><CountUpValue value={totalEmployees} /></h3>
            </div>
            <Magnet className="dashboard-stat-magnet" range={145} maxOffset={5}>
              <div
              style={{
                width: '44px',
                height: '44px',
                borderRadius: '12px',
                background: 'rgba(99, 102, 241, 0.15)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                color: 'var(--accent-primary)',
              }}
              >
                <Users size={22} />
              </div>
            </Magnet>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: '0.35rem', fontSize: '0.8125rem', color: 'var(--accent-cyan)' }}>
            <span>Manage workforce directory</span>
            <ArrowRight size={14} />
          </div>
        </div>

        {/* Total Agencies */}
        <div
          className="glass-panel dashboard-stat-card"
          style={{ padding: '1.5rem', cursor: 'pointer' }}
          onClick={() => onNavigate('agencies')}
        >
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', marginBottom: '1rem' }}>
            <div>
              <span style={{ fontSize: '0.8125rem', color: 'var(--text-muted)', fontWeight: 500 }}>
                Active Agencies
              </span>
              <h3 style={{ fontSize: '2rem', marginTop: '0.25rem' }}><CountUpValue value={agencies.length} /></h3>
            </div>
            <Magnet className="dashboard-stat-magnet" range={145} maxOffset={5}>
              <div
              style={{
                width: '44px',
                height: '44px',
                borderRadius: '12px',
                background: 'rgba(139, 92, 246, 0.15)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                color: 'var(--accent-secondary)',
              }}
              >
                <Building2 size={22} />
              </div>
            </Magnet>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: '0.35rem', fontSize: '0.8125rem', color: 'var(--accent-secondary)' }}>
            <span>Agency & leave policies</span>
            <ArrowRight size={14} />
          </div>
        </div>

        {/* Today's Attendance Rate */}
        <div
          className="glass-panel dashboard-stat-card"
          style={{ padding: '1.5rem', cursor: 'pointer' }}
          onClick={() => onNavigate('attendance')}
        >
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', marginBottom: '1rem' }}>
            <div>
              <span style={{ fontSize: '0.8125rem', color: 'var(--text-muted)', fontWeight: 500 }}>
                Today's Attendance
              </span>
              <h3 style={{ fontSize: '2rem', marginTop: '0.25rem' }}><CountUpValue value={attendanceRate} />%</h3>
            </div>
            <Magnet className="dashboard-stat-magnet" range={145} maxOffset={5}>
              <div
              style={{
                width: '44px',
                height: '44px',
                borderRadius: '12px',
                background: 'rgba(16, 185, 129, 0.15)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                color: 'var(--accent-emerald)',
              }}
              >
                <CalendarCheck2 size={22} />
              </div>
            </Magnet>
          </div>
          <div style={{ fontSize: '0.8125rem', color: 'var(--text-muted)' }}>
            <span style={{ color: 'var(--accent-emerald)', fontWeight: 600 }}>{regularPresent} Present</span>
            {' • '}
            <span style={{ color: '#a78bfa', fontWeight: 600 }}>{todayStats.paid_leave} Paid Leave</span>
            {' • '}
            <span style={{ color: '#22d3ee', fontWeight: 600 }}>{todayStats.on_site} On Site</span>
            {' • '}
            <span style={{ color: '#f472b6', fontWeight: 600 }}>{todayStats.absent} Absent</span>
            {' • '}
            <span style={{ color: 'var(--accent-amber)', fontWeight: 600 }}>{todayStats.half_day} Half-Day</span>
            {' • '}
            <span style={{ color: '#f87171', fontWeight: 600 }}>{todayStats.holiday} Holiday</span>
          </div>
        </div>

        {/* Flagged Regularizations */}
        <div
          className="glass-panel dashboard-stat-card"
          style={{ padding: '1.5rem', cursor: 'pointer' }}
          onClick={() => onNavigate('flags')}
        >
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', marginBottom: '1rem' }}>
            <div>
              <span style={{ fontSize: '0.8125rem', color: 'var(--text-muted)', fontWeight: 500 }}>
                Pending Regularizations
              </span>
              <h3 style={{ fontSize: '2rem', marginTop: '0.25rem', color: flagCounts.open > 0 ? '#fb7185' : 'var(--text-main)' }}>
                <CountUpValue value={flagCounts.open} />
              </h3>
            </div>
            <Magnet className="dashboard-stat-magnet" range={145} maxOffset={5}>
              <div
              style={{
                width: '44px',
                height: '44px',
                borderRadius: '12px',
                background: flagCounts.open > 0 ? 'rgba(244, 63, 94, 0.15)' : 'rgba(255, 255, 255, 0.05)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                color: flagCounts.open > 0 ? 'var(--accent-rose)' : 'var(--text-dim)',
              }}
              >
                <AlertTriangle size={22} />
              </div>
            </Magnet>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: '0.35rem', fontSize: '0.8125rem', color: 'var(--text-muted)' }}>
            <span>{flagCounts.total} total flags recorded</span>
            <ArrowRight size={14} />
          </div>
        </div>
      </div>

      {/* Attendance Status Progress Bar */}
      <div className="glass-panel" style={{ padding: '1.75rem' }}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '1.25rem' }}>
          <div>
            <h3 style={{ fontSize: '1.125rem' }}>Today's Live Attendance Progress</h3>
            <p style={{ fontSize: '0.8125rem', color: 'var(--text-muted)' }}>
              Breakdown of today's attendance records across all agencies
            </p>
          </div>
          <button onClick={() => onNavigate('attendance')} className="btn btn-secondary btn-sm">
            View Sheet
          </button>
        </div>

        {totalEmployees > 0 ? (
          <div>
            <div
              style={{
                height: '14px',
                borderRadius: '7px',
                background: 'rgba(255, 255, 255, 0.06)',
                display: 'flex',
                overflow: 'hidden',
                marginBottom: '1rem',
              }}
            >
              <div
                style={{
                  width: `${(regularPresent / totalEmployees) * 100}%`,
                  background: 'var(--gradient-emerald)',
                  transition: 'width 0.4s ease',
                }}
                title={`Present: ${regularPresent}`}
              />
              <div
                style={{
                  width: `${(todayStats.on_site / totalEmployees) * 100}%`,
                  background: 'linear-gradient(135deg, #0891b2, #06b6d4)',
                  transition: 'width 0.4s ease',
                }}
                title={`On Site: ${todayStats.on_site}`}
              />
              <div
                style={{
                  width: `${(todayStats.paid_leave / totalEmployees) * 100}%`,
                  background: '#8b5cf6',
                  transition: 'width 0.4s ease',
                }}
                title={`Paid Leave (counts as present): ${todayStats.paid_leave}`}
              />
              <div
                style={{
                  width: `${(todayStats.half_day / totalEmployees) * 100}%`,
                  background: 'var(--gradient-amber)',
                  transition: 'width 0.4s ease',
                }}
                title={`Half Day: ${todayStats.half_day}`}
              />
              <div
                style={{
                  width: `${(todayStats.holiday / totalEmployees) * 100}%`,
                  background: '#ef4444',
                  transition: 'width 0.4s ease',
                }}
                title={`Holiday: ${todayStats.holiday}`}
              />
              <div
                style={{
                  width: `${(todayStats.absent / totalEmployees) * 100}%`,
                  background: 'linear-gradient(135deg, #db2777, #ec4899)',
                  transition: 'width 0.4s ease',
                }}
                title={`Absent: ${todayStats.absent}`}
              />
            </div>

            <div
              style={{
                display: 'flex',
                gap: '1.5rem',
                flexWrap: 'wrap',
                fontSize: '0.8125rem',
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem' }}>
                <span style={{ width: '10px', height: '10px', borderRadius: '50%', background: '#8b5cf6' }} />
                <span>Paid Leave: <strong>{todayStats.paid_leave}</strong></span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem' }}>
                <span style={{ width: '10px', height: '10px', borderRadius: '50%', background: '#10b981' }} />
                <span>Present: <strong>{regularPresent}</strong></span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem' }}>
                <span style={{ width: '10px', height: '10px', borderRadius: '50%', background: '#22d3ee' }} />
                <span>On Site: <strong>{todayStats.on_site}</strong></span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem' }}>
                <span style={{ width: '10px', height: '10px', borderRadius: '50%', background: '#f59e0b' }} />
                <span>Half Day: <strong>{todayStats.half_day}</strong></span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem' }}>
                <span style={{ width: '10px', height: '10px', borderRadius: '50%', background: '#ef4444' }} />
                <span>Holiday: <strong>{todayStats.holiday}</strong></span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem' }}>
                <span style={{ width: '10px', height: '10px', borderRadius: '50%', background: '#ec4899' }} />
                <span>Absent: <strong>{todayStats.absent}</strong></span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem', color: 'var(--text-dim)' }}>
                <span style={{ width: '10px', height: '10px', borderRadius: '50%', background: 'rgba(255, 255, 255, 0.2)' }} />
                <span>Unmarked: <strong>{todayStats.unmarked}</strong></span>
              </div>
            </div>
          </div>
        ) : (
          <p style={{ color: 'var(--text-dim)', fontSize: '0.875rem' }}>
            No employees registered yet. Click "Add Employee" to get started.
          </p>
        )}
      </div>

      {/* Quick Launch Cards */}
      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fit, minmax(280px, 1fr))',
          gap: '1.25rem',
        }}
      >
        <div
          className="glass-panel"
          style={{ padding: '1.5rem', cursor: 'pointer' }}
          onClick={() => onNavigate('leaves')}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: '0.875rem', marginBottom: '0.75rem' }}>
            <div
              style={{
                width: '40px',
                height: '40px',
                borderRadius: '10px',
                background: 'rgba(6, 182, 212, 0.15)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                color: 'var(--accent-cyan)',
              }}
            >
              <CalendarDays size={20} />
            </div>
            <div>
              <h4 style={{ fontSize: '1rem' }}>Leave Engine & Balances</h4>
              <p style={{ fontSize: '0.8125rem', color: 'var(--text-muted)' }}>
                Accruals, monthly carry forwards & adjustments
              </p>
            </div>
          </div>
          <p style={{ fontSize: '0.8125rem', color: 'var(--text-dim)', marginBottom: '0.75rem' }}>
            Calculates live monthly leaves (e.g. 1.25/mo), carry forward balances, and allows manual credit/debit adjustments.
          </p>
          <div style={{ display: 'flex', alignItems: 'center', gap: '0.35rem', fontSize: '0.8125rem', color: 'var(--accent-cyan)' }}>
            <span>View Balances</span> <ArrowRight size={14} />
          </div>
        </div>

        <div
          className="glass-panel"
          style={{ padding: '1.5rem', cursor: 'pointer' }}
          onClick={() => onNavigate('reports')}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: '0.875rem', marginBottom: '0.75rem' }}>
            <div
              style={{
                width: '40px',
                height: '40px',
                borderRadius: '10px',
                background: 'rgba(16, 185, 129, 0.15)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                color: 'var(--accent-emerald)',
              }}
            >
              <FileSpreadsheet size={20} />
            </div>
            <div>
              <h4 style={{ fontSize: '1rem' }}>Excel Reports & Export</h4>
              <p style={{ fontSize: '0.8125rem', color: 'var(--text-muted)' }}>
                Instant .xlsx exports of monthly attendance & leaves
              </p>
            </div>
          </div>
          <p style={{ fontSize: '0.8125rem', color: 'var(--text-dim)', marginBottom: '0.75rem' }}>
            Export attendance matrices, employee directories, and leave balance sheets for auditing or payroll.
          </p>
          <div style={{ display: 'flex', alignItems: 'center', gap: '0.35rem', fontSize: '0.8125rem', color: 'var(--accent-emerald)' }}>
            <span>Generate Reports</span> <ArrowRight size={14} />
          </div>
        </div>
      </div>
      {companyCalendarOpen && (
        <CompanyCalendarModal
          employees={employees}
          onClose={() => setCompanyCalendarOpen(false)}
        />
      )}
    </div>
  );
};
