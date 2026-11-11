import React, { useState, useEffect } from 'react';
import { GlareButton } from '../../components/GlareButton';
import { DatePicker } from '../../components/DatePicker';
import {
  CheckCircle2,
  XCircle,
  Clock,
  Save,
  Search,
  Filter,
  Users,
  Grid,
  List,
  ChevronLeft,
  ChevronRight,
  Sparkles,
  Trash2,
} from 'lucide-react';
import {
  attendanceApi,
  employeeApi,
  agencyApi,
  Employee,
  Agency,
  AttendanceStatus,
  AttendanceRecord,
} from '../../api/client';
import { useToast } from '../../components/Toast';
import {
  CALENDAR_MARKER_STYLES,
  getCalendarHoliday,
  getCalendarMarker,
} from '../../utils/calendarHolidays';

const CALENDAR_LEGEND_ITEMS = [
  { kind: 'standard', label: 'Standard holiday' },
  { kind: 'sunday', label: 'Sunday' },
  { kind: 'second-saturday', label: '2nd Saturday' },
  { kind: 'fourth-saturday', label: '4th Saturday' },
  { kind: 'optional', label: 'Optional holiday · working day' },
] as const;

export const AttendanceManagementView: React.FC = () => {
  const [viewMode, setViewMode] = useState<'daily' | 'matrix'>('daily');

  // Daily Mode States
  const [selectedDate, setSelectedDate] = useState(new Date().toISOString().split('T')[0]);
  const [employees, setEmployees] = useState<Employee[]>([]);
  const [agencies, setAgencies] = useState<Agency[]>([]);
  const [selectedAgency, setSelectedAgency] = useState<string>('ALL');
  const [search, setSearch] = useState('');
  const [attendanceMap, setAttendanceMap] = useState<
    Record<number, { status: AttendanceStatus; remarks: string; record_id?: number }>
  >({});
  const [saving, setSaving] = useState(false);
  const [loading, setLoading] = useState(true);

  // Matrix Mode States
  const [matrixYear, setMatrixYear] = useState(new Date().getFullYear());
  const [matrixMonth, setMatrixMonth] = useState(new Date().getMonth() + 1);
  const [matrixData, setMatrixData] = useState<{
    year: number;
    month: number;
    days_in_month: number;
    dates: string[];
    employees: {
      id: number;
      full_name: string;
      agency_name: string;
      stats: { present: number; paid_leave: number; on_site: number; absent: number; half_day: number; holiday: number };
      records: Record<string, AttendanceStatus>;
    }[];
  } | null>(null);
  const [matrixLoading, setMatrixLoading] = useState(false);

  const { showToast } = useToast();

  useEffect(() => {
    loadInitial();
  }, []);

  useEffect(() => {
    if (viewMode === 'daily') {
      loadDailyAttendance(selectedDate);
    } else {
      loadMatrix(matrixYear, matrixMonth);
    }
  }, [selectedDate, viewMode, matrixYear, matrixMonth]);

  const loadInitial = async () => {
    try {
      const [empList, agencyList] = await Promise.all([
        employeeApi.getAll(),
        agencyApi.getAll(),
      ]);
      setEmployees(empList);
      setAgencies(agencyList);
    } catch (err: any) {
      showToast(err.message || 'Failed to load initial workforce', 'error');
    }
  };

  const loadDailyAttendance = async (date: string) => {
    setLoading(true);
    try {
      const res = await attendanceApi.getByDate(date);
      const map: Record<number, { status: AttendanceStatus; remarks: string; record_id?: number }> = {};

      const recordsList: any[] = Array.isArray(res)
        ? res
        : Array.isArray((res as any)?.records)
        ? (res as any).records
        : [];

      recordsList.forEach((rec) => {
        if (rec && rec.status) {
          map[rec.employee_id] = {
            status: rec.status,
            remarks: rec.remarks || '',
            record_id: rec.record_id || undefined,
          };
        }
      });

      setAttendanceMap(map);
    } catch (err: any) {
      showToast(err.message || 'Failed to load attendance records', 'error');
    } finally {
      setLoading(false);
    }
  };

  const loadMatrix = async (year: number, month: number) => {
    setMatrixLoading(true);
    try {
      const data = await attendanceApi.getMonthSummary(year, month);
      setMatrixData(data);
    } catch (err: any) {
      showToast(err.message || 'Failed to load month matrix', 'error');
    } finally {
      setMatrixLoading(false);
    }
  };

  const setStatus = (empId: number, status: AttendanceStatus) => {
    setAttendanceMap((prev) => ({
      ...prev,
      [empId]: {
        status,
        remarks: prev[empId]?.remarks || '',
        record_id: prev[empId]?.record_id,
      },
    }));
  };

  const setRemarks = (empId: number, remarks: string) => {
    setAttendanceMap((prev) => ({
      ...prev,
      [empId]: {
        status: prev[empId]?.status || 'PRESENT',
        remarks,
        record_id: prev[empId]?.record_id,
      },
    }));
  };

  const markAll = (status: AttendanceStatus) => {
    const nextMap = { ...attendanceMap };
    filteredEmployees.forEach((emp) => {
      nextMap[emp.id] = {
        status,
        remarks: nextMap[emp.id]?.remarks || '',
        record_id: nextMap[emp.id]?.record_id,
      };
    });
    setAttendanceMap(nextMap);
    const labels: Record<AttendanceStatus, string> = {
      PRESENT: 'Present',
      ON_SITE: 'On Site',
      PAID_LEAVE: 'Paid Leave',
      ABSENT: 'Absent',
      HALF_DAY: 'Half Day',
      HOLIDAY: 'Holiday',
    };
    showToast(`Marked ${filteredEmployees.length} employees as ${labels[status]}`, 'info');
  };

  const handleDeleteRecord = async (empId: number) => {
    const recordId = attendanceMap[empId]?.record_id;
    if (!recordId) return;
    if (!window.confirm('Delete this attendance record? The change will remain in attendance history.')) return;
    try {
      await attendanceApi.deleteRecord(recordId);
      showToast('Attendance record deleted and history retained', 'success');
      await loadDailyAttendance(selectedDate);
    } catch (err: any) {
      showToast(err.message || 'Failed to delete attendance record', 'error');
    }
  };

  const handleSaveBatch = async () => {
    setSaving(true);
    try {
      const recordsToSave = Object.entries(attendanceMap).map(([empId, data]) => ({
        employee_id: parseInt(empId),
        status: data.status,
        remarks: data.remarks || undefined,
      }));

      await attendanceApi.markBatch(selectedDate, recordsToSave);
      showToast(`Attendance saved for ${selectedDate}!`, 'success');
      loadDailyAttendance(selectedDate);
    } catch (err: any) {
      showToast(err.message || 'Failed to save attendance', 'error');
    } finally {
      setSaving(false);
    }
  };

  const filteredEmployees = employees.filter((emp) => {
    const matchesSearch =
      emp.full_name.toLowerCase().includes(search.toLowerCase()) ||
      emp.email.toLowerCase().includes(search.toLowerCase());
    const matchesAgency =
      selectedAgency === 'ALL' || emp.agency_id.toString() === selectedAgency;
    return matchesSearch && matchesAgency;
  });

  // Calculate day summary metrics
  const markedCount = Object.keys(attendanceMap).length;
  let presentCount = 0;
  let paidLeaveCount = 0;
  let onSiteCount = 0;
  let absentCount = 0;
  let halfDayCount = 0;
  let holidayCount = 0;
  Object.values(attendanceMap).forEach((v) => {
    if (v.status === 'PRESENT') presentCount++;
    if (v.status === 'PAID_LEAVE') paidLeaveCount++;
    else if (v.status === 'ON_SITE') onSiteCount++;
    else if (v.status === 'ABSENT') absentCount++;
    else if (v.status === 'HALF_DAY') halfDayCount++;
    else if (v.status === 'HOLIDAY') holidayCount++;
  });
  const selectedHoliday = getCalendarHoliday(selectedDate);
  const selectedCalendarMarker = getCalendarMarker(selectedDate);
  const selectedMarkerStyle = selectedCalendarMarker
    ? CALENDAR_MARKER_STYLES[selectedCalendarMarker.kind]
    : undefined;

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: '1.5rem' }}>
      {/* Top Header & View Mode Switcher */}
      <div
        style={{
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          flexWrap: 'wrap',
          gap: '1rem',
        }}
      >
        <div>
          <h2 style={{ fontSize: '1.5rem', marginBottom: '0.25rem' }}>Attendance Management</h2>
          <p style={{ color: 'var(--text-muted)', fontSize: '0.875rem' }}>
            Mark daily attendance, enter past/historical records, or view monthly matrix
          </p>
        </div>

        <div
          style={{
            display: 'flex',
            background: 'var(--bg-input)',
            padding: '0.25rem',
            borderRadius: 'var(--radius-md)',
            border: '1px solid var(--border-subtle)',
          }}
        >
          <button
            onClick={() => setViewMode('daily')}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '0.4rem',
              padding: '0.5rem 0.875rem',
              borderRadius: 'var(--radius-sm)',
              border: 'none',
              cursor: 'pointer',
              fontSize: '0.8125rem',
              fontWeight: 600,
              background: viewMode === 'daily' ? 'var(--gradient-brand)' : 'transparent',
              color: viewMode === 'daily' ? '#fff' : 'var(--text-muted)',
              transition: 'all 0.15s ease',
            }}
          >
            <List size={15} /> Daily Sheet
          </button>
          <button
            onClick={() => setViewMode('matrix')}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '0.4rem',
              padding: '0.5rem 0.875rem',
              borderRadius: 'var(--radius-sm)',
              border: 'none',
              cursor: 'pointer',
              fontSize: '0.8125rem',
              fontWeight: 600,
              background: viewMode === 'matrix' ? 'var(--gradient-brand)' : 'transparent',
              color: viewMode === 'matrix' ? '#fff' : 'var(--text-muted)',
              transition: 'all 0.15s ease',
            }}
          >
            <Grid size={15} /> Monthly Matrix
          </button>
        </div>
      </div>

      {viewMode === 'daily' ? (
        <>
          {/* Daily Controls Toolbar */}
          <div
            className="glass-panel"
            style={{
              padding: '1.25rem',
              display: 'flex',
              flexWrap: 'wrap',
              gap: '1rem',
              alignItems: 'center',
              justifyContent: 'space-between',
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: '0.875rem', flexWrap: 'wrap' }}>
              {/* Date Input */}
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem' }}>
                <DatePicker
                  className="form-control"
                  style={{ width: '160px', padding: '0.5rem 0.75rem' }}
                  value={selectedDate}
                  onChange={setSelectedDate}
                  ariaLabel="Attendance date"
                />
              </div>

              {/* Agency Filter */}
              <select
                className="form-control"
                style={{ width: '180px', padding: '0.5rem 0.75rem' }}
                value={selectedAgency}
                onChange={(e) => setSelectedAgency(e.target.value)}
              >
                <option value="ALL">All Agencies ({employees.length})</option>
                {agencies.map((a) => (
                  <option key={a.id} value={a.id.toString()}>
                    {a.name}
                  </option>
                ))}
              </select>

              {/* Search */}
              <div style={{ position: 'relative', width: '220px' }}>
                <Search
                  size={15}
                  style={{
                    position: 'absolute',
                    left: '0.75rem',
                    top: '50%',
                    transform: 'translateY(-50%)',
                    color: 'var(--text-dim)',
                  }}
                />
                <input
                  type="text"
                  className="form-control"
                  style={{ padding: '0.5rem 0.75rem 0.5rem 2.2rem', fontSize: '0.8125rem' }}
                  placeholder="Filter by name..."
                  value={search}
                  onChange={(e) => setSearch(e.target.value)}
                />
              </div>
            </div>

            {/* Quick Actions & Save */}
            <div style={{ display: 'flex', alignItems: 'center', gap: '0.75rem', flexWrap: 'wrap' }}>
              <button
                type="button"
                onClick={() => markAll('PRESENT')}
                className="btn btn-secondary btn-sm"
              >
                Mark All Present
              </button>
              <GlareButton
                type="button"
                onClick={handleSaveBatch}
                className="btn btn-primary"
                disabled={saving}
              >
                <Save size={16} /> {saving ? 'Saving...' : 'Save Attendance'}
              </GlareButton>
            </div>
          </div>

          {selectedCalendarMarker && selectedMarkerStyle && (
            <div
              className="glass-panel"
              style={{
                padding: '0.875rem 1rem',
                display: 'flex',
                justifyContent: 'space-between',
                alignItems: 'center',
                gap: '1rem',
                flexWrap: 'wrap',
                borderColor: selectedMarkerStyle.border,
                background: selectedMarkerStyle.background,
              }}
            >
              <div>
                <strong style={{ color: selectedMarkerStyle.color }}>
                  {selectedCalendarMarker.kind === 'standard'
                    ? `Standard Holiday: ${selectedCalendarMarker.name}`
                    : selectedCalendarMarker.kind === 'optional'
                    ? `Optional Holiday: ${selectedCalendarMarker.name}`
                    : `${selectedCalendarMarker.name} Holiday`}
                  {selectedHoliday?.kind === 'optional' && selectedCalendarMarker.kind !== 'optional'
                    ? ` · ${selectedHoliday.name} (optional holiday)`
                    : ''}
                </strong>
                <span style={{ color: 'var(--text-muted)', fontSize: '0.8125rem', marginLeft: '0.5rem' }}>
                  {selectedCalendarMarker.isNonWorkingDay
                    ? 'Weekly or standard non-working day. Mark employees as Holiday, or record attendance for anyone working.'
                    : 'This optional holiday remains a working day.'}
                </span>
              </div>
              {selectedCalendarMarker.isNonWorkingDay && (
                <button type="button" className="btn btn-secondary btn-sm" onClick={() => markAll('HOLIDAY')}>
                  Mark All Holiday
                </button>
              )}
            </div>
          )}

          {/* Day Metrics Ticker */}
          <div
            style={{
              display: 'flex',
              gap: '1.25rem',
              flexWrap: 'wrap',
              fontSize: '0.875rem',
              padding: '0 0.5rem',
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem' }}>
              <span className="badge badge-present">{presentCount} Present</span>
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem' }}>
              <span className="badge badge-paid-leave">
                {paidLeaveCount} Paid Leave
              </span>
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem' }}>
              <span className="badge badge-on-site">
                {onSiteCount} On Site
              </span>
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem' }}>
              <span className="badge badge-half-day">{halfDayCount} Half Day</span>
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem' }}>
              <span className="badge badge-holiday">
                {holidayCount} Holiday
              </span>
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem' }}>
              <span className="badge badge-absent">{absentCount} Absent</span>
            </div>
            <div style={{ color: 'var(--text-dim)', marginLeft: 'auto' }}>
              {markedCount} of {filteredEmployees.length} employees recorded
            </div>
          </div>

          {/* Daily Attendance Table */}
          <div className="glass-panel" style={{ overflow: 'hidden' }}>
            <div className="data-table-wrapper">
              <table className="data-table">
                <thead>
                  <tr>
                    <th>Employee Name</th>
                    <th>Agency</th>
                    <th style={{ textAlign: 'center' }}>Attendance Status</th>
                    <th>Notes / Remarks</th>
                  </tr>
                </thead>
                <tbody>
                  {filteredEmployees.length > 0 ? (
                    filteredEmployees.map((emp) => {
                      const current = attendanceMap[emp.id]?.status;
                      const currentRemarks = attendanceMap[emp.id]?.remarks || '';

                      return (
                        <tr key={emp.id}>
                          <td>
                            <div style={{ fontWeight: 600 }}>{emp.full_name}</div>
                            <div style={{ fontSize: '0.75rem', color: 'var(--text-dim)' }}>
                              Joined: {emp.date_of_joining}
                            </div>
                          </td>
                          <td>
                            <span
                              className="badge"
                              style={{
                                background: 'rgba(99, 102, 241, 0.12)',
                                color: '#a5b4fc',
                                border: '1px solid rgba(99, 102, 241, 0.3)',
                              }}
                            >
                              {emp.agency?.name || 'Unassigned'}
                            </span>
                          </td>
                          <td style={{ textAlign: 'center' }}>
                            <div
                              style={{
                                display: 'inline-flex',
                                gap: '0.35rem',
                                background: 'rgba(255, 255, 255, 0.03)',
                                padding: '0.25rem',
                                borderRadius: 'var(--radius-md)',
                                border: '1px solid var(--border-subtle)',
                              }}
                            >
                              <button
                                type="button"
                                onClick={() => setStatus(emp.id, 'PRESENT')}
                                style={{
                                  padding: '0.35rem 0.75rem',
                                  fontSize: '0.8125rem',
                                  fontWeight: 600,
                                  borderRadius: 'var(--radius-sm)',
                                  border: 'none',
                                  cursor: 'pointer',
                                  transition: 'all 0.15s ease',
                                  background:
                                    current === 'PRESENT'
                                      ? 'var(--gradient-emerald)'
                                      : 'transparent',
                                  color: current === 'PRESENT' ? '#fff' : 'var(--text-muted)',
                                }}
                              >
                                Present
                              </button>
                              <button
                                type="button"
                                onClick={() => setStatus(emp.id, 'ON_SITE')}
                                title="On Site; counts as present"
                                style={{
                                  padding: '0.35rem 0.6rem',
                                  fontSize: '0.8125rem',
                                  fontWeight: 600,
                                  borderRadius: 'var(--radius-sm)',
                                  border: 'none',
                                  cursor: 'pointer',
                                  transition: 'all 0.15s ease',
                                  background: current === 'ON_SITE' ? 'linear-gradient(135deg, #0891b2, #06b6d4)' : 'transparent',
                                  color: current === 'ON_SITE' ? '#fff' : 'var(--text-muted)',
                                }}
                              >
                                On Site
                              </button>
                              <button
                                type="button"
                                onClick={() => setStatus(emp.id, 'PAID_LEAVE')}
                                title="Paid Leave; counts as present and deducts agency-policy leave"
                                style={{
                                  padding: '0.35rem 0.6rem',
                                  fontSize: '0.75rem',
                                  fontWeight: 600,
                                  borderRadius: 'var(--radius-sm)',
                                  border: 'none',
                                  cursor: 'pointer',
                                  transition: 'all 0.15s ease',
                                  background: current === 'PAID_LEAVE' ? 'rgba(139, 92, 246, 0.8)' : 'transparent',
                                  color: current === 'PAID_LEAVE' ? '#fff' : 'var(--text-muted)',
                                }}
                              >
                                Paid Leave
                              </button>
                              <button
                                type="button"
                                onClick={() => setStatus(emp.id, 'HALF_DAY')}
                                style={{
                                  padding: '0.35rem 0.75rem',
                                  fontSize: '0.8125rem',
                                  fontWeight: 600,
                                  borderRadius: 'var(--radius-sm)',
                                  border: 'none',
                                  cursor: 'pointer',
                                  transition: 'all 0.15s ease',
                                  background:
                                    current === 'HALF_DAY'
                                      ? 'var(--gradient-amber)'
                                      : 'transparent',
                                  color: current === 'HALF_DAY' ? '#fff' : 'var(--text-muted)',
                                }}
                              >
                                Half Day
                              </button>
                              <button
                                type="button"
                                onClick={() => setStatus(emp.id, 'ABSENT')}
                                style={{
                                  padding: '0.35rem 0.75rem',
                                  fontSize: '0.8125rem',
                                  fontWeight: 600,
                                  borderRadius: 'var(--radius-sm)',
                                  border: 'none',
                                  cursor: 'pointer',
                                  transition: 'all 0.15s ease',
                                  background: current === 'ABSENT' ? 'linear-gradient(135deg, #db2777, #ec4899)' : 'transparent',
                                  color: current === 'ABSENT' ? '#fff' : 'var(--text-muted)',
                                }}
                              >
                                Absent
                              </button>
                              <button
                                type="button"
                                onClick={() => setStatus(emp.id, 'HOLIDAY')}
                                title="Holiday; does not count as a working day"
                                style={{
                                  padding: '0.35rem 0.6rem',
                                  fontSize: '0.75rem',
                                  fontWeight: 600,
                                  borderRadius: 'var(--radius-sm)',
                                  border: 'none',
                                  cursor: 'pointer',
                                  transition: 'all 0.15s ease',
                                  background: current === 'HOLIDAY' ? 'linear-gradient(135deg, #dc2626, #ef4444)' : 'transparent',
                                  color: current === 'HOLIDAY' ? '#fff' : 'var(--text-muted)',
                                }}
                              >
                                Holiday
                              </button>
                              {current && attendanceMap[emp.id]?.record_id && (
                                <button
                                  type="button"
                                  onClick={() => handleDeleteRecord(emp.id)}
                                  title="Delete attendance record (audit history is retained)"
                                  aria-label={`Delete ${emp.full_name}'s attendance record`}
                                  style={{
                                    display: 'inline-flex',
                                    alignItems: 'center',
                                    padding: '0.35rem 0.5rem',
                                    border: 'none',
                                    borderRadius: 'var(--radius-sm)',
                                    background: 'transparent',
                                    color: 'var(--text-muted)',
                                    cursor: 'pointer',
                                  }}
                                >
                                  <Trash2 size={15} />
                                </button>
                              )}
                            </div>
                          </td>
                          <td style={{ minWidth: '220px' }}>
                            <input
                              type="text"
                              className="form-control"
                              style={{ padding: '0.375rem 0.625rem', fontSize: '0.8125rem' }}
                              placeholder="Optional remarks..."
                              value={currentRemarks}
                              onChange={(e) => setRemarks(emp.id, e.target.value)}
                            />
                          </td>
                        </tr>
                      );
                    })
                  ) : (
                    <tr>
                      <td colSpan={4} style={{ textAlign: 'center', padding: '3rem', color: 'var(--text-dim)' }}>
                        No employees found matching filter.
                      </td>
                    </tr>
                  )}
                </tbody>
              </table>
            </div>
          </div>
        </>
      ) : (
        /* Monthly Matrix Grid */
        <div style={{ display: 'flex', flexDirection: 'column', gap: '1.25rem' }}>
          {/* Month & Year Selectors */}
          <div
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
            <div style={{ display: 'flex', alignItems: 'center', gap: '0.75rem' }}>
              <select
                className="form-control"
                style={{ width: '150px' }}
                value={matrixMonth}
                onChange={(e) => setMatrixMonth(parseInt(e.target.value))}
              >
                {[
                  'January', 'February', 'March', 'April', 'May', 'June',
                  'July', 'August', 'September', 'October', 'November', 'December'
                ].map((name, i) => (
                  <option key={i} value={i + 1}>
                    {name}
                  </option>
                ))}
              </select>

              <select
                className="form-control"
                style={{ width: '110px' }}
                value={matrixYear}
                onChange={(e) => setMatrixYear(parseInt(e.target.value))}
              >
                {[2024, 2025, 2026, 2027].map((y) => (
                  <option key={y} value={y}>
                    {y}
                  </option>
                ))}
              </select>
            </div>

            {/* Legend */}
            <div style={{ display: 'flex', gap: '0.75rem 1rem', flexWrap: 'wrap', fontSize: '0.8125rem' }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.35rem' }}>
                <span style={{ width: '12px', height: '12px', borderRadius: '3px', background: '#10b981' }} />
                <span>Present</span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.35rem' }}>
                <span style={{ width: '12px', height: '12px', borderRadius: '3px', background: '#06b6d4' }} />
                <span>On Site</span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.35rem' }}>
                <span style={{ width: '12px', height: '12px', borderRadius: '3px', background: '#8b5cf6' }} />
                <span>Paid Leave</span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.35rem' }}>
                <span style={{ width: '12px', height: '12px', borderRadius: '3px', background: '#f59e0b' }} />
                <span>Half Day</span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.35rem' }}>
                <span style={{ width: '12px', height: '12px', borderRadius: '3px', background: '#ef4444' }} />
                <span>Holiday</span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.35rem' }}>
                <span style={{ width: '12px', height: '12px', borderRadius: '3px', background: '#ec4899' }} />
                <span>Absent</span>
              </div>
            </div>
            <div style={{ display: 'flex', gap: '0.75rem 1rem', flexWrap: 'wrap', fontSize: '0.75rem', color: 'var(--text-muted)' }}>
              {CALENDAR_LEGEND_ITEMS.map((item) => {
                const markerStyle = CALENDAR_MARKER_STYLES[item.kind];
                return (
                  <div key={item.kind} style={{ display: 'flex', alignItems: 'center', gap: '0.35rem' }}>
                    <span
                      style={{
                        width: '12px',
                        height: '12px',
                        borderRadius: '3px',
                        background: markerStyle.background,
                        border: `1px solid ${markerStyle.border}`,
                      }}
                    />
                    <span>{item.label}</span>
                  </div>
                );
              })}
            </div>
          </div>

          {/* Matrix Table */}
          <div className="glass-panel" style={{ overflow: 'hidden' }}>
            <div className="data-table-wrapper" style={{ maxHeight: '600px' }}>
              <table className="data-table" style={{ fontSize: '0.75rem' }}>
                <thead>
                  <tr>
                    <th style={{ position: 'sticky', left: 0, background: 'var(--bg-card-solid)', zIndex: 2, minWidth: '160px' }}>
                      Employee
                    </th>
                    <th style={{ minWidth: '100px' }}>Agency</th>
                    {matrixData?.dates.map((dateStr) => {
                      const dayNum = parseInt(dateStr.split('-')[2]);
                      const calendarHoliday = getCalendarHoliday(dateStr);
                      const calendarMarker = getCalendarMarker(dateStr);
                      const markerStyle = calendarMarker
                        ? CALENDAR_MARKER_STYLES[calendarMarker.kind]
                        : undefined;
                      const holidayNote = calendarHoliday?.kind === 'optional'
                        && calendarMarker?.kind !== 'optional'
                        ? ` · ${calendarHoliday.name} (optional holiday)`
                        : '';
                      return (
                        <th
                          key={dateStr}
                          title={calendarMarker
                            ? `${calendarMarker.name}${calendarHoliday?.kind === 'standard' ? ' (standard holiday)' : calendarHoliday?.kind === 'optional' ? ' (optional holiday; working day)' : ' (weekly non-working day)'}${holidayNote}`
                            : dateStr}
                          style={{
                            textAlign: 'center',
                            padding: '0.5rem 0.25rem',
                            minWidth: '76px',
                            background: markerStyle?.background,
                          }}
                        >
                          <div>{dayNum}</div>
                          {calendarMarker && markerStyle && (
                            <small style={{ color: markerStyle.color, fontWeight: 600 }}>
                              {calendarMarker.label}
                            </small>
                          )}
                        </th>
                      );
                    })}
                    <th style={{ textAlign: 'center', color: '#34d399' }}>Present</th>
                    <th style={{ textAlign: 'center', color: '#c4b5fd' }}>Paid Leave</th>
                    <th style={{ textAlign: 'center', color: '#22d3ee' }}>On Site</th>
                    <th style={{ textAlign: 'center', color: '#fbbf24' }}>Half Day</th>
                    <th style={{ textAlign: 'center', color: '#f87171' }}>Holiday</th>
                    <th style={{ textAlign: 'center', color: '#f472b6' }}>Absent</th>
                  </tr>
                </thead>
                <tbody>
                  {matrixData && matrixData.employees.length > 0 ? (
                    matrixData.employees.map((row) => (
                      <tr key={row.id}>
                        <td
                          style={{
                            position: 'sticky',
                            left: 0,
                            background: 'var(--bg-card-solid)',
                            fontWeight: 600,
                            zIndex: 1,
                          }}
                        >
                          {row.full_name}
                        </td>
                        <td style={{ color: 'var(--text-dim)' }}>{row.agency_name}</td>
                        {matrixData.dates.map((dateStr) => {
                          const status = row.records[dateStr];
                          const calendarHoliday = getCalendarHoliday(dateStr);
                          const calendarMarker = getCalendarMarker(dateStr);
                          const markerStyle = calendarMarker
                            ? CALENDAR_MARKER_STYLES[calendarMarker.kind]
                            : undefined;
                          const displayStatus = status ?? (calendarMarker?.isNonWorkingDay ? 'HOLIDAY' : undefined);
                          let bg = 'transparent';
                          let text = '—';
                          let color = 'rgba(255, 255, 255, 0.15)';

                          if (displayStatus === 'PRESENT') {
                            bg = 'rgba(16, 185, 129, 0.2)';
                            color = '#34d399';
                            text = 'Present';
                          } else if (displayStatus === 'ON_SITE') {
                            bg = 'rgba(6, 182, 212, 0.2)';
                            color = '#22d3ee';
                            text = 'On Site';
                          } else if (displayStatus === 'PAID_LEAVE') {
                            bg = 'rgba(139, 92, 246, 0.2)';
                            color = '#c4b5fd';
                            text = 'Paid Leave';
                          } else if (displayStatus === 'HALF_DAY') {
                            bg = 'rgba(245, 158, 11, 0.2)';
                            color = '#fbbf24';
                            text = 'Half Day';
                          } else if (displayStatus === 'ABSENT') {
                            bg = 'rgba(236, 72, 153, 0.2)';
                            color = '#f472b6';
                            text = 'Absent';
                          } else if (displayStatus === 'HOLIDAY') {
                            bg = markerStyle?.background ?? 'rgba(239, 68, 68, 0.15)';
                            color = markerStyle?.color ?? '#f87171';
                            text = status === 'HOLIDAY' || calendarMarker?.kind === 'standard'
                              ? 'Holiday'
                              : calendarMarker?.label ?? 'Holiday';
                          }

                          return (
                            <td
                              key={dateStr}
                              style={{
                                textAlign: 'center',
                                padding: '0.4rem 0.35rem',
                                background: bg,
                                color: color,
                                fontWeight: displayStatus ? 700 : 400,
                                minWidth: '76px',
                              }}
                              title={calendarMarker
                                ? `${text === '—' ? calendarMarker.name : `${text} — ${calendarMarker.name}`}${calendarHoliday?.kind === 'optional' ? ` · ${calendarHoliday.name} (optional holiday; working day)` : calendarMarker.isNonWorkingDay ? ' · non-working day' : ' · working day'}`
                                : text}
                            >
                              {text}
                            </td>
                          );
                        })}
                        <td style={{ textAlign: 'center', fontWeight: 700, color: '#34d399' }}>
                          {row.stats.present}
                        </td>
                        <td style={{ textAlign: 'center', fontWeight: 700, color: '#c4b5fd' }}>
                          {row.stats.paid_leave}
                        </td>
                        <td style={{ textAlign: 'center', fontWeight: 700, color: '#22d3ee' }}>
                          {row.stats.on_site}
                        </td>
                        <td style={{ textAlign: 'center', fontWeight: 700, color: '#fbbf24' }}>
                          {row.stats.half_day}
                        </td>
                        <td style={{ textAlign: 'center', fontWeight: 700, color: '#f87171' }}>
                          {row.stats.holiday}
                        </td>
                        <td style={{ textAlign: 'center', fontWeight: 700, color: '#f472b6' }}>
                          {row.stats.absent}
                        </td>
                      </tr>
                    ))
                  ) : (
                    <tr>
                      <td colSpan={matrixData ? matrixData.days_in_month + 8 : 39} style={{ textAlign: 'center', padding: '3rem', color: 'var(--text-dim)' }}>
                        {matrixLoading ? 'Generating monthly matrix...' : 'No records found for this month.'}
                      </td>
                    </tr>
                  )}
                </tbody>
              </table>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
