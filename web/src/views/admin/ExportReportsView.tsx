import React, { useState } from 'react';
import { GlareButton } from '../../components/GlareButton';
import {
  FileSpreadsheet,
  Download,
  Calendar,
  Users,
  CalendarCheck2,
  AlertTriangle,
} from 'lucide-react';
import { getStoredToken } from '../../api/client';
import { useToast } from '../../components/Toast';

export const ExportReportsView: React.FC = () => {
  const [year, setYear] = useState<number>(new Date().getFullYear());
  const [month, setMonth] = useState<number>(new Date().getMonth() + 1);
  const [downloading, setDownloading] = useState<string | null>(null);
  const { showToast } = useToast();

  const handleDownload = async (type: string, url: string, filename: string) => {
    setDownloading(type);
    try {
      const token = getStoredToken();
      const res = await fetch(url, {
        headers: token ? { Authorization: `Bearer ${token}` } : {},
      });

      if (!res.ok) {
        throw new Error('Export generation failed');
      }

      const blob = await res.blob();
      const downloadUrl = window.URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = downloadUrl;
      a.download = filename;
      document.body.appendChild(a);
      a.click();
      window.URL.revokeObjectURL(downloadUrl);
      document.body.removeChild(a);

      showToast(`Exported ${filename} successfully!`, 'success');
    } catch (err: any) {
      showToast(err.message || 'Failed to download report', 'error');
    } finally {
      setDownloading(null);
    }
  };

  const monthNames = [
    'January', 'February', 'March', 'April', 'May', 'June',
    'July', 'August', 'September', 'October', 'November', 'December'
  ];

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: '1.5rem' }}>
      {/* Top Header */}
      <div>
        <h2 style={{ fontSize: '1.5rem', marginBottom: '0.25rem' }}>Excel Reports & Data Exports</h2>
        <p style={{ color: 'var(--text-muted)', fontSize: '0.875rem' }}>
          Download formatted production spreadsheets (.xlsx) for payroll, auditing, and records
        </p>
      </div>

      {/* Date Controls */}
      <div
        className="glass-panel"
        style={{
          padding: '1.25rem',
          display: 'flex',
          alignItems: 'center',
          gap: '1rem',
          flexWrap: 'wrap',
        }}
      >
        <span style={{ fontWeight: 600, fontSize: '0.875rem', color: 'var(--text-main)' }}>
          Report Period:
        </span>

        <select
          className="form-control"
          style={{ width: '160px' }}
          value={month}
          onChange={(e) => setMonth(parseInt(e.target.value))}
        >
          {monthNames.map((name, i) => (
            <option key={i} value={i + 1}>
              {name}
            </option>
          ))}
        </select>

        <select
          className="form-control"
          style={{ width: '120px' }}
          value={year}
          onChange={(e) => setYear(parseInt(e.target.value))}
        >
          {[2024, 2025, 2026, 2027].map((y) => (
            <option key={y} value={y}>
              Year {y}
            </option>
          ))}
        </select>
      </div>

      {/* Export Cards Grid */}
      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fit, minmax(320px, 1fr))',
          gap: '1.25rem',
        }}
      >
        {/* Attendance Sheet Export */}
        <div
          className="glass-panel"
          style={{
            padding: '1.75rem',
            display: 'flex',
            flexDirection: 'column',
            justifyContent: 'space-between',
            gap: '1.25rem',
          }}
        >
          <div>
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
                marginBottom: '1rem',
              }}
            >
              <CalendarCheck2 size={24} />
            </div>

            <h3 style={{ fontSize: '1.125rem', marginBottom: '0.35rem' }}>
              Monthly Attendance Sheet
            </h3>
            <p style={{ fontSize: '0.875rem', color: 'var(--text-muted)' }}>
          Complete day-by-day attendance register for {monthNames[month - 1]} {year} with Present, On Site, Paid Leave, Holiday, Half Day, and Absent totals per employee.
            </p>
          </div>

          <GlareButton
            onClick={() =>
              handleDownload(
                'attendance',
                `/api/export/attendance?year=${year}&month=${month}`,
                `attendance_${year}_${month}.xlsx`
              )
            }
            className="btn btn-primary"
            disabled={downloading === 'attendance'}
          >
            <Download size={16} />
            {downloading === 'attendance' ? 'Generating Excel...' : 'Download .xlsx'}
          </GlareButton>
        </div>

        {/* Leave Balances Export */}
        <div
          className="glass-panel"
          style={{
            padding: '1.75rem',
            display: 'flex',
            flexDirection: 'column',
            justifyContent: 'space-between',
            gap: '1.25rem',
          }}
        >
          <div>
            <div
              style={{
                width: '44px',
                height: '44px',
                borderRadius: '12px',
                background: 'rgba(6, 182, 212, 0.15)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                color: 'var(--accent-cyan)',
                marginBottom: '1rem',
              }}
            >
              <Calendar size={24} />
            </div>

            <h3 style={{ fontSize: '1.125rem', marginBottom: '0.35rem' }}>
              Leave Balances & Entitlements
            </h3>
            <p style={{ fontSize: '0.875rem', color: 'var(--text-muted)' }}>
              Breakdown of total accrued leaves, carry forward, adjustments, leaves consumed, and net available balance for Year {year}.
            </p>
          </div>

          <GlareButton
            onClick={() =>
              handleDownload(
                'leaves',
                `/api/export/leaves?year=${year}`,
                `leave_balances_${year}.xlsx`
              )
            }
            className="btn btn-primary"
            disabled={downloading === 'leaves'}
          >
            <Download size={16} />
            {downloading === 'leaves' ? 'Generating Excel...' : 'Download .xlsx'}
          </GlareButton>
        </div>

        {/* Employee Directory Export */}
        <div
          className="glass-panel"
          style={{
            padding: '1.75rem',
            display: 'flex',
            flexDirection: 'column',
            justifyContent: 'space-between',
            gap: '1.25rem',
          }}
        >
          <div>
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
                marginBottom: '1rem',
              }}
            >
              <Users size={24} />
            </div>

            <h3 style={{ fontSize: '1.125rem', marginBottom: '0.35rem' }}>
              Workforce & Agency Directory
            </h3>
            <p style={{ fontSize: '0.875rem', color: 'var(--text-muted)' }}>
              Master export of all active employees, contact details, agency affiliations, and joining dates.
            </p>
          </div>

          <button
            onClick={() =>
              handleDownload('employees', '/api/export/employees', 'employees_directory.xlsx')
            }
            className="btn btn-secondary"
            disabled={downloading === 'employees'}
          >
            <Download size={16} />
            {downloading === 'employees' ? 'Generating Excel...' : 'Download .xlsx'}
          </button>
        </div>

        {/* Regularization Flags Export */}
        <div
          className="glass-panel"
          style={{
            padding: '1.75rem',
            display: 'flex',
            flexDirection: 'column',
            justifyContent: 'space-between',
            gap: '1.25rem',
          }}
        >
          <div>
            <div
              style={{
                width: '44px',
                height: '44px',
                borderRadius: '12px',
                background: 'rgba(244, 63, 94, 0.15)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                color: 'var(--accent-rose)',
                marginBottom: '1rem',
              }}
            >
              <AlertTriangle size={24} />
            </div>

            <h3 style={{ fontSize: '1.125rem', marginBottom: '0.35rem' }}>
              Attendance Regularization Log
            </h3>
            <p style={{ fontSize: '0.875rem', color: 'var(--text-muted)' }}>
              Audit trail of all attendance discrepancy claims, employee reasons, status, and administrator resolution remarks.
            </p>
          </div>

          <button
            onClick={() =>
              handleDownload('flags', '/api/export/flags', 'attendance_flags_log.xlsx')
            }
            className="btn btn-secondary"
            disabled={downloading === 'flags'}
          >
            <Download size={16} />
            {downloading === 'flags' ? 'Generating Excel...' : 'Download .xlsx'}
          </button>
        </div>
      </div>
    </div>
  );
};
