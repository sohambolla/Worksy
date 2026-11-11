import React, { useState, useEffect } from 'react';
import { GlareButton } from '../../components/GlareButton';
import { ModalPortal } from '../../components/ModalPortal';
import {
  AlertTriangle,
  CheckCircle,
  Clock,
  MessageSquare,
  Search,
  Filter,
  User,
  Calendar,
  Check,
  ShieldCheck,
} from 'lucide-react';
import {
  flagApi,
  attendanceApi,
  AttendanceFlag,
  FlagStatus,
  AttendanceStatus,
} from '../../api/client';
import { useToast } from '../../components/Toast';

export const FlagManagementView: React.FC = () => {
  const [flags, setFlags] = useState<AttendanceFlag[]>([]);
  const [statusFilter, setStatusFilter] = useState<'ALL' | FlagStatus>('ALL');
  const [counts, setCounts] = useState({ open: 0, under_review: 0, resolved: 0, total: 0 });
  const [loading, setLoading] = useState(true);

  // Review Modal
  const [showReviewModal, setShowReviewModal] = useState(false);
  const [activeFlag, setActiveFlag] = useState<AttendanceFlag | null>(null);
  const [newStatus, setNewStatus] = useState<FlagStatus>('RESOLVED');
  const [resolutionNote, setResolutionNote] = useState('');
  const [rectifyAttendance, setRectifyAttendance] = useState<AttendanceStatus | 'NONE'>('PRESENT');
  const [submitting, setSubmitting] = useState(false);

  const { showToast } = useToast();

  useEffect(() => {
    loadData();
  }, [statusFilter]);

  const loadData = async () => {
    setLoading(true);
    try {
      const [list, countData] = await Promise.all([
        flagApi.getAll(statusFilter !== 'ALL' ? { status: statusFilter } : undefined),
        flagApi.getCounts(),
      ]);
      setFlags(list);
      setCounts(countData);
    } catch (err: any) {
      showToast(err.message || 'Failed to load regularization flags', 'error');
    } finally {
      setLoading(false);
    }
  };

  const openReview = (flag: AttendanceFlag) => {
    setActiveFlag(flag);
    setNewStatus(flag.status === 'OPEN' ? 'RESOLVED' : flag.status);
    setResolutionNote(flag.resolution_note || '');
    setRectifyAttendance('PRESENT');
    setShowReviewModal(true);
  };

  const handleResolveSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!activeFlag) return;
    setSubmitting(true);

    try {
      // 1. Update the flag status & note
      await flagApi.resolve(activeFlag.id, newStatus, resolutionNote.trim());

      // 2. If admin opted to rectify attendance for that date, do so automatically
      if (rectifyAttendance !== 'NONE') {
        await attendanceApi.markBatch(activeFlag.date, [
          {
            employee_id: activeFlag.employee_id,
            status: rectifyAttendance,
            remarks: `Regularized: ${resolutionNote || 'Admin resolved discrepancy'}`,
          },
        ]);
      }

      showToast(`Flag updated to ${newStatus}!`, 'success');
      setShowReviewModal(false);
      setActiveFlag(null);
      loadData();
    } catch (err: any) {
      showToast(err.message || 'Failed to update flag', 'error');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: '1.5rem' }}>
      {/* Top Header */}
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
          <h2 style={{ fontSize: '1.5rem', marginBottom: '0.25rem' }}>
            Attendance Regularization & Flags
          </h2>
          <p style={{ color: 'var(--text-muted)', fontSize: '0.875rem' }}>
            Review employee discrepancy claims, approve regularizations, and rectify attendance
          </p>
        </div>

        {/* Status Filter Tabs */}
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
            onClick={() => setStatusFilter('ALL')}
            style={{
              padding: '0.45rem 0.875rem',
              borderRadius: 'var(--radius-sm)',
              border: 'none',
              cursor: 'pointer',
              fontSize: '0.8125rem',
              fontWeight: 600,
              background: statusFilter === 'ALL' ? 'var(--gradient-brand)' : 'transparent',
              color: statusFilter === 'ALL' ? '#fff' : 'var(--text-muted)',
            }}
          >
            All ({counts.total})
          </button>
          <button
            onClick={() => setStatusFilter('OPEN')}
            style={{
              padding: '0.45rem 0.875rem',
              borderRadius: 'var(--radius-sm)',
              border: 'none',
              cursor: 'pointer',
              fontSize: '0.8125rem',
              fontWeight: 600,
              background: statusFilter === 'OPEN' ? 'rgba(244, 63, 94, 0.3)' : 'transparent',
              color: statusFilter === 'OPEN' ? '#fb7185' : 'var(--text-muted)',
            }}
          >
            Open ({counts.open})
          </button>
          <button
            onClick={() => setStatusFilter('UNDER_REVIEW')}
            style={{
              padding: '0.45rem 0.875rem',
              borderRadius: 'var(--radius-sm)',
              border: 'none',
              cursor: 'pointer',
              fontSize: '0.8125rem',
              fontWeight: 600,
              background: statusFilter === 'UNDER_REVIEW' ? 'rgba(245, 158, 11, 0.3)' : 'transparent',
              color: statusFilter === 'UNDER_REVIEW' ? '#fbbf24' : 'var(--text-muted)',
            }}
          >
            Review ({counts.under_review})
          </button>
          <button
            onClick={() => setStatusFilter('RESOLVED')}
            style={{
              padding: '0.45rem 0.875rem',
              borderRadius: 'var(--radius-sm)',
              border: 'none',
              cursor: 'pointer',
              fontSize: '0.8125rem',
              fontWeight: 600,
              background: statusFilter === 'RESOLVED' ? 'rgba(16, 185, 129, 0.3)' : 'transparent',
              color: statusFilter === 'RESOLVED' ? '#34d399' : 'var(--text-muted)',
            }}
          >
            Resolved ({counts.resolved})
          </button>
        </div>
      </div>

      {/* Flag Cards List */}
      <div style={{ display: 'flex', flexDirection: 'column', gap: '1rem' }}>
        {flags.length > 0 ? (
          flags.map((flag) => {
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
                  padding: '1.25rem 1.5rem',
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'center',
                  flexWrap: 'wrap',
                  gap: '1.25rem',
                }}
              >
                <div style={{ display: 'flex', alignItems: 'flex-start', gap: '1rem', flex: 1, minWidth: '280px' }}>
                  <div
                    style={{
                      width: '42px',
                      height: '42px',
                      borderRadius: '12px',
                      background:
                        flag.status === 'OPEN'
                          ? 'rgba(244, 63, 94, 0.15)'
                          : flag.status === 'UNDER_REVIEW'
                          ? 'rgba(245, 158, 11, 0.15)'
                          : 'rgba(16, 185, 129, 0.15)',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      color:
                        flag.status === 'OPEN'
                          ? '#fb7185'
                          : flag.status === 'UNDER_REVIEW'
                          ? '#fbbf24'
                          : '#34d399',
                      flexShrink: 0,
                    }}
                  >
                    <AlertTriangle size={20} />
                  </div>

                  <div style={{ display: 'flex', flexDirection: 'column', gap: '0.35rem' }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: '0.75rem', flexWrap: 'wrap' }}>
                      <strong style={{ fontSize: '1rem', color: 'var(--text-main)' }}>
                        {flag.employee?.full_name || `Employee #${flag.employee_id}`}
                      </strong>
                      <span className={`badge ${badgeClass}`}>{flag.status.replace('_', ' ')}</span>
                      <span style={{ fontSize: '0.8125rem', color: 'var(--text-dim)', display: 'flex', alignItems: 'center', gap: '0.35rem' }}>
                        <Calendar size={13} />
                        Date affected: <strong style={{ color: 'var(--accent-cyan)' }}>{flag.date}</strong>
                      </span>
                    </div>

                    <p style={{ color: 'var(--text-muted)', fontSize: '0.875rem' }}>
                      "{flag.reason}"
                    </p>

                    {flag.resolution_note && (
                      <div
                        style={{
                          marginTop: '0.35rem',
                          padding: '0.5rem 0.75rem',
                          borderRadius: 'var(--radius-sm)',
                          background: 'rgba(255, 255, 255, 0.03)',
                          border: '1px solid var(--border-subtle)',
                          fontSize: '0.8125rem',
                          color: '#34d399',
                        }}
                      >
                        <strong>Resolution Note:</strong> {flag.resolution_note}
                      </div>
                    )}
                  </div>
                </div>

                <div style={{ display: 'flex', alignItems: 'center', gap: '0.75rem' }}>
                  <GlareButton
                    onClick={() => openReview(flag)}
                    className="btn btn-primary btn-sm"
                  >
                    {flag.status === 'RESOLVED' ? 'Update Review' : 'Review & Resolve'}
                  </GlareButton>
                </div>
              </div>
            );
          })
        ) : (
          <div
            className="glass-panel"
            style={{
              padding: '3.5rem',
              textAlign: 'center',
              color: 'var(--text-dim)',
            }}
          >
            <CheckCircle size={36} color="var(--accent-emerald)" style={{ margin: '0 auto 1rem', opacity: 0.8 }} />
            <h4 style={{ fontSize: '1.125rem', color: 'var(--text-main)', marginBottom: '0.25rem' }}>
              No Flagged Discrepancies
            </h4>
            <p style={{ fontSize: '0.875rem' }}>
              {statusFilter === 'ALL'
                ? 'All attendance records are regularized.'
                : `No flags found with status: ${statusFilter}`}
            </p>
          </div>
        )}
      </div>

      {/* Review & Resolve Modal */}
      {showReviewModal && activeFlag && (
        <ModalPortal>
          <div className="modal-content" style={{ maxWidth: '520px' }}>
            <div className="modal-header">
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.625rem' }}>
                <div
                  style={{
                    width: '36px',
                    height: '36px',
                    borderRadius: '8px',
                    background: 'rgba(16, 185, 129, 0.15)',
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    color: 'var(--accent-emerald)',
                  }}
                >
                  <ShieldCheck size={20} />
                </div>
                <div>
                  <h3 style={{ fontSize: '1.125rem' }}>Regularize Discrepancy</h3>
                  <p style={{ fontSize: '0.8125rem', color: 'var(--text-muted)' }}>
                    Resolve issue for {activeFlag.employee?.full_name} on {activeFlag.date}
                  </p>
                </div>
              </div>
            </div>

            <form onSubmit={handleResolveSubmit}>
              <div className="modal-body">
                {/* Employee's original remark */}
                <div
                  style={{
                    background: 'rgba(255, 255, 255, 0.03)',
                    border: '1px solid var(--border-subtle)',
                    borderRadius: 'var(--radius-md)',
                    padding: '0.875rem 1rem',
                    marginBottom: '1.25rem',
                  }}
                >
                  <span style={{ fontSize: '0.75rem', color: 'var(--text-muted)', textTransform: 'uppercase' }}>
                    Employee's Submitted Note
                  </span>
                  <div style={{ fontSize: '0.9375rem', color: 'var(--text-main)', marginTop: '0.25rem' }}>
                    "{activeFlag.reason}"
                  </div>
                </div>

                {/* Status selection */}
                <div className="form-group">
                  <label className="form-label">Update Status</label>
                  <select
                    className="form-control"
                    value={newStatus}
                    onChange={(e) => setNewStatus(e.target.value as FlagStatus)}
                  >
                    <option value="UNDER_REVIEW">UNDER REVIEW</option>
                    <option value="RESOLVED">RESOLVED</option>
                    <option value="OPEN">RE-OPEN</option>
                  </select>
                </div>

                {/* Rectify Attendance record */}
                <div className="form-group">
                  <label className="form-label">
                    Directly Rectify Attendance for {activeFlag.date}
                  </label>
                  <select
                    className="form-control"
                    value={rectifyAttendance}
                    onChange={(e) => setRectifyAttendance(e.target.value as any)}
                  >
                    <option value="PRESENT">Mark as PRESENT (Rectified)</option>
                    <option value="ON_SITE">Mark as On Site (counts as present)</option>
                    <option value="PAID_LEAVE">Mark as Paid Leave</option>
                    <option value="HALF_DAY">Mark as Half Day</option>
                    <option value="HOLIDAY">Mark as Holiday</option>
                    <option value="ABSENT">Keep as Absent</option>
                    <option value="NONE">Do not change attendance record</option>
                  </select>
                </div>

                {/* Resolution note */}
                <div className="form-group" style={{ marginBottom: 0 }}>
                  <label className="form-label">Admin Resolution Note</label>
                  <textarea
                    className="form-control"
                    rows={3}
                    placeholder="e.g. Verified with agency supervisor; marked present."
                    value={resolutionNote}
                    onChange={(e) => setResolutionNote(e.target.value)}
                  />
                </div>
              </div>

              <div className="modal-footer">
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={() => setShowReviewModal(false)}
                  disabled={submitting}
                >
                  Cancel
                </button>
                <GlareButton type="submit" className="btn btn-primary" disabled={submitting}>
                  {submitting ? 'Updating...' : 'Save Resolution'}
                </GlareButton>
              </div>
            </form>
          </div>
        </ModalPortal>
      )}
    </div>
  );
};
