import React, { useState, useEffect } from 'react';
import { GlareButton } from '../../components/GlareButton';
import { ModalPortal } from '../../components/ModalPortal';
import {
  Building2,
  Plus,
  Settings2,
  Sliders,
  CheckCircle,
  HelpCircle,
  Clock,
  Sparkles,
  Edit,
  Trash2,
} from 'lucide-react';
import {
  agencyApi,
  Agency,
  AgencyLeavePolicy,
} from '../../api/client';
import { useToast } from '../../components/Toast';

export const AgencyManagementView: React.FC = () => {
  const [agencies, setAgencies] = useState<Agency[]>([]);
  const [policies, setPolicies] = useState<AgencyLeavePolicy[]>([]);
  const [loading, setLoading] = useState(true);

  // Agency Modal
  const [showAgencyModal, setShowAgencyModal] = useState(false);
  const [agencyName, setAgencyName] = useState('');
  const [agencyNumber, setAgencyNumber] = useState('');
  const [editingAgency, setEditingAgency] = useState<Agency | null>(null);
  const [agencyToDelete, setAgencyToDelete] = useState<Agency | null>(null);
  const [deletingAgency, setDeletingAgency] = useState(false);

  // Policy Modal
  const [showPolicyModal, setShowPolicyModal] = useState(false);
  const [selectedAgency, setSelectedAgency] = useState<Agency | null>(null);
  const [leavesPerMonth, setLeavesPerMonth] = useState('1.25');
  const [carryForward, setCarryForward] = useState(true);
  const [maxCarryForward, setMaxCarryForward] = useState('0');
  const [startMonth, setStartMonth] = useState('1');
  const [endMonth, setEndMonth] = useState('12');
  const [submitting, setSubmitting] = useState(false);

  const { showToast } = useToast();

  useEffect(() => {
    loadData();
  }, []);

  const loadData = async () => {
    setLoading(true);
    try {
      const [agencyList, policyList] = await Promise.all([
        agencyApi.getAll(),
        agencyApi.getAllPolicies(),
      ]);
      setAgencies(agencyList);
      setPolicies(policyList);
    } catch (err: any) {
      showToast(err.message || 'Failed to load agencies', 'error');
    } finally {
      setLoading(false);
    }
  };

  const handleSaveAgency = async (e: React.FormEvent) => {
    e.preventDefault();
    setSubmitting(true);
    try {
      if (editingAgency) {
        await agencyApi.update(editingAgency.id, {
          name: agencyName.trim(),
          agency_number: agencyNumber.trim() || null,
        });
        showToast('Agency updated successfully', 'success');
      } else {
        const created = await agencyApi.create(
          agencyName.trim(),
          agencyNumber.trim() || undefined,
        );
        showToast(`Agency "${created.name}" created!`, 'success');
        // Pre-configure policy modal for the newly created agency
        openPolicyModal(created);
      }
      setShowAgencyModal(false);
      setEditingAgency(null);
      setAgencyName('');
      setAgencyNumber('');
      loadData();
    } catch (err: any) {
      showToast(err.message || 'Failed to save agency', 'error');
    } finally {
      setSubmitting(false);
    }
  };

  const handleDeleteAgency = async () => {
    if (!agencyToDelete) return;
    setDeletingAgency(true);
    try {
      await agencyApi.delete(agencyToDelete.id);
      showToast(`Agency "${agencyToDelete.name}" removed`, 'success');
      setAgencyToDelete(null);
      await loadData();
    } catch (err: any) {
      showToast(err.message || 'Failed to delete agency', 'error');
    } finally {
      setDeletingAgency(false);
    }
  };

  const openPolicyModal = (agency: Agency) => {
    setSelectedAgency(agency);
    const existing = policies.find((p) => p.agency_id === agency.id);
    if (existing) {
      setLeavesPerMonth(existing.leaves_per_month.toString());
      setCarryForward(existing.carry_forward);
      setMaxCarryForward(existing.max_carry_forward.toString());
      setStartMonth(existing.leave_year_start_month.toString());
      setEndMonth(existing.leave_year_end_month.toString());
    } else {
      setLeavesPerMonth('1.25');
      setCarryForward(true);
      setMaxCarryForward('0');
      setStartMonth('1');
      setEndMonth('12');
    }
    setShowPolicyModal(true);
  };

  const handleSavePolicy = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!selectedAgency) return;
    setSubmitting(true);

    try {
      await agencyApi.savePolicy({
        agency_id: selectedAgency.id,
        leaves_per_month: parseFloat(leavesPerMonth),
        paid_leave_deduction_days: 1,
        allow_negative_balance: false,
        carry_forward: carryForward,
        max_carry_forward: parseFloat(maxCarryForward) || 0,
        leave_year_start_month: parseInt(startMonth),
        leave_year_end_month: parseInt(endMonth),
      });

      showToast(`Leave policy configured for ${selectedAgency.name}`, 'success');
      setShowPolicyModal(false);
      setSelectedAgency(null);
      loadData();
    } catch (err: any) {
      showToast(err.message || 'Failed to save leave policy', 'error');
    } finally {
      setSubmitting(false);
    }
  };

  const getPolicyForAgency = (agencyId: number) => {
    return policies.find((p) => p.agency_id === agencyId);
  };

  const monthNames = [
    'January', 'February', 'March', 'April', 'May', 'June',
    'July', 'August', 'September', 'October', 'November', 'December'
  ];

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
          <h2 style={{ fontSize: '1.5rem', marginBottom: '0.25rem' }}>Agencies & Leave Rules</h2>
          <p style={{ color: 'var(--text-muted)', fontSize: '0.875rem' }}>
            Configure individual leave structures (e.g. 1.25 leaves/month with carry forward) per agency
          </p>
        </div>

        <GlareButton
          onClick={() => {
            setEditingAgency(null);
            setAgencyName('');
            setAgencyNumber('');
            setShowAgencyModal(true);
          }}
          className="btn btn-primary"
        >
          <Plus size={16} /> Add Agency
        </GlareButton>
      </div>

      {/* Agencies Grid */}
      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fit, minmax(320px, 1fr))',
          gap: '1.25rem',
        }}
      >
        {agencies.length > 0 ? (
          agencies.map((agency) => {
            const policy = getPolicyForAgency(agency.id);
            return (
              <div
                key={agency.id}
                className="glass-panel"
                style={{
                  padding: '1.5rem',
                  display: 'flex',
                  flexDirection: 'column',
                  justifyContent: 'space-between',
                  gap: '1.25rem',
                }}
              >
                <div>
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', marginBottom: '0.75rem' }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: '0.75rem' }}>
                      <div
                        style={{
                          width: '42px',
                          height: '42px',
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
                      <div>
                        <h3 style={{ fontSize: '1.125rem' }}>{agency.name}</h3>
                        <span style={{ fontSize: '0.75rem', color: 'var(--text-dim)' }}>
                          Agency #: {agency.agency_number || 'N/A'}
                        </span>
                      </div>
                    </div>

                    <div style={{ display: 'flex', gap: '0.25rem' }}>
                      <button
                        onClick={() => {
                          setEditingAgency(agency);
                          setAgencyName(agency.name);
                          setAgencyNumber(agency.agency_number || '');
                          setShowAgencyModal(true);
                        }}
                        className="btn btn-ghost btn-sm"
                        title="Edit Agency"
                        aria-label={`Edit ${agency.name}`}
                      >
                        <Edit size={14} />
                      </button>
                      <button
                        onClick={() => setAgencyToDelete(agency)}
                        className="btn btn-ghost btn-sm"
                        title="Delete Agency"
                        aria-label={`Delete ${agency.name}`}
                        style={{ color: 'var(--danger, #f87171)' }}
                      >
                        <Trash2 size={14} />
                      </button>
                    </div>
                  </div>

                  {/* Policy Highlights Card */}
                  <div
                    style={{
                      background: 'rgba(255, 255, 255, 0.03)',
                      border: '1px solid var(--border-subtle)',
                      borderRadius: 'var(--radius-md)',
                      padding: '1rem',
                      display: 'flex',
                      flexDirection: 'column',
                      gap: '0.5rem',
                    }}
                  >
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                      <span style={{ fontSize: '0.8125rem', color: 'var(--text-muted)' }}>Monthly Accrual</span>
                      <strong style={{ fontSize: '1rem', color: 'var(--accent-cyan)' }}>
                        {policy ? `${policy.leaves_per_month} leaves/mo` : '1.25 leaves/mo (default)'}
                      </strong>
                    </div>

                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                      <span style={{ fontSize: '0.8125rem', color: 'var(--text-muted)' }}>Paid Leave Deduction</span>
                      <strong style={{ fontSize: '0.875rem', color: '#a78bfa' }}>
                        1 day per Paid Leave day
                      </strong>
                    </div>

                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                      <span style={{ fontSize: '0.8125rem', color: 'var(--text-muted)' }}>Carry Forward</span>
                      <span
                        className={`badge ${policy?.carry_forward !== false ? 'badge-resolved' : 'badge-absent'}`}
                        style={{ fontSize: '0.7rem' }}
                      >
                        {policy?.carry_forward !== false ? 'Enabled' : 'Disabled'}
                      </span>
                    </div>

                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                      <span style={{ fontSize: '0.8125rem', color: 'var(--text-muted)' }}>Leave Cycle</span>
                      <span style={{ fontSize: '0.8125rem', color: 'var(--text-dim)' }}>
                        {policy
                          ? `${monthNames[policy.leave_year_start_month - 1].slice(0, 3)} – ${monthNames[policy.leave_year_end_month - 1].slice(0, 3)}`
                          : 'Jan – Dec'}
                      </span>
                    </div>
                  </div>
                </div>

                <button
                  onClick={() => openPolicyModal(agency)}
                  className="btn btn-secondary"
                  style={{ width: '100%', gap: '0.5rem' }}
                >
                  <Sliders size={15} /> Configure Leave Policy
                </button>
              </div>
            );
          })
        ) : (
          <div
            className="glass-panel"
            style={{
              padding: '3rem',
              textAlign: 'center',
              gridColumn: '1 / -1',
              color: 'var(--text-dim)',
            }}
          >
            {loading ? 'Loading agencies...' : 'No agencies created yet. Click "Add Agency" to create one.'}
          </div>
        )}
      </div>

      {/* Add / Edit Agency Modal */}
      {agencyToDelete && (
        <ModalPortal>
          <div className="modal-content" style={{ maxWidth: '440px' }}>
            <div className="modal-header">
              <h3 style={{ fontSize: '1.125rem' }}>Delete Agency?</h3>
            </div>
            <div className="modal-body">
              <p style={{ color: 'var(--text-muted)', lineHeight: 1.6 }}>
                Remove <strong style={{ color: 'var(--text-primary)' }}>{agencyToDelete.name}</strong> from active agencies?
                Its attendance, leave, and policy history will be retained. Agencies with active employees cannot be deleted;
                reassign or deactivate those employees first.
              </p>
            </div>
            <div className="modal-footer">
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() => setAgencyToDelete(null)}
                disabled={deletingAgency}
              >
                Cancel
              </button>
              <button
                type="button"
                className="btn btn-primary"
                onClick={handleDeleteAgency}
                disabled={deletingAgency}
                style={{ background: '#dc2626', borderColor: '#dc2626' }}
              >
                {deletingAgency ? 'Deleting...' : 'Delete Agency'}
              </button>
            </div>
          </div>
        </ModalPortal>
      )}

      {showAgencyModal && (
        <ModalPortal>
          <div className="modal-content" style={{ maxWidth: '440px' }}>
            <div className="modal-header">
              <h3 style={{ fontSize: '1.125rem' }}>
                {editingAgency ? 'Edit Agency' : 'Add New Agency'}
              </h3>
            </div>

            <form onSubmit={handleSaveAgency}>
              <div className="modal-body">
                <div className="form-group">
                  <label className="form-label">Agency Name *</label>
                  <input
                    type="text"
                    className="form-control"
                    placeholder="e.g. Acme Tech Solutions"
                    value={agencyName}
                    onChange={(e) => setAgencyName(e.target.value)}
                    required
                  />
                </div>

                <div className="form-group" style={{ marginBottom: 0 }}>
                  <label className="form-label">Agency Identification Number (optional)</label>
                  <input
                    type="text"
                    className="form-control"
                    placeholder="e.g. AGY-2026-901"
                    value={agencyNumber}
                    onChange={(e) => setAgencyNumber(e.target.value)}
                  />
                </div>

              </div>

              <div className="modal-footer">
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={() => setShowAgencyModal(false)}
                  disabled={submitting}
                >
                  Cancel
                </button>
                <GlareButton type="submit" className="btn btn-primary" disabled={submitting}>
                  {submitting ? 'Saving...' : editingAgency ? 'Update Agency' : 'Create Agency'}
                </GlareButton>
              </div>
            </form>
          </div>
        </ModalPortal>
      )}

      {/* Configure Leave Policy Modal */}
      {showPolicyModal && selectedAgency && (
        <ModalPortal>
          <div className="modal-content" style={{ maxWidth: '520px' }}>
            <div className="modal-header">
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.625rem' }}>
                <div
                  style={{
                    width: '36px',
                    height: '36px',
                    borderRadius: '8px',
                    background: 'rgba(6, 182, 212, 0.15)',
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    color: 'var(--accent-cyan)',
                  }}
                >
                  <Sliders size={20} />
                </div>
                <div>
                  <h3 style={{ fontSize: '1.125rem' }}>Leave Policy Configuration</h3>
                  <p style={{ fontSize: '0.8125rem', color: 'var(--text-muted)' }}>
                    Setting rules for {selectedAgency.name}
                  </p>
                </div>
              </div>
            </div>

            <form onSubmit={handleSavePolicy}>
              <div className="modal-body">
                {/* Leaves per month */}
                <div className="form-group">
                  <label className="form-label">
                    Leaves Entitled Per Month (e.g. 1.25, 1.5, 2.0)
                  </label>
                  <input
                    type="number"
                    step="0.05"
                    min="0"
                    max="10"
                    className="form-control"
                    value={leavesPerMonth}
                    onChange={(e) => setLeavesPerMonth(e.target.value)}
                    required
                  />
                  <span style={{ fontSize: '0.75rem', color: 'var(--text-dim)', marginTop: '0.2rem' }}>
                    Annual equivalent: {(parseFloat(leavesPerMonth) || 0) * 12} days/year.
                  </span>
                </div>

                <div className="form-group" style={{ padding: '0.8rem 1rem', border: '1px solid var(--border-subtle)', borderRadius: 'var(--radius-md)', color: 'var(--text-muted)', fontSize: '0.85rem' }}>
                  Each Paid Leave day uses exactly 1 available leave day. Leave balances cannot go below zero.
                </div>

                {/* Carry Forward Toggle */}
                <div
                  className="form-group"
                  style={{
                    display: 'flex',
                    flexDirection: 'row',
                    justifyContent: 'space-between',
                    alignItems: 'center',
                    background: 'rgba(255, 255, 255, 0.03)',
                    padding: '0.875rem 1rem',
                    borderRadius: 'var(--radius-md)',
                    border: '1px solid var(--border-subtle)',
                  }}
                >
                  <div>
                    <div style={{ fontWeight: 600, fontSize: '0.875rem' }}>
                      Carry Forward Unused Leaves
                    </div>
                    <div style={{ fontSize: '0.75rem', color: 'var(--text-muted)' }}>
                      Accumulate unused monthly balance to subsequent months/years
                    </div>
                  </div>
                  <input
                    type="checkbox"
                    checked={carryForward}
                    onChange={(e) => setCarryForward(e.target.checked)}
                    style={{ width: '18px', height: '18px', cursor: 'pointer', accentColor: 'var(--accent-primary)' }}
                  />
                </div>

                {carryForward && (
                  <div className="form-group">
                    <label className="form-label">Max Carry Forward Days (0 = unlimited)</label>
                    <input
                      type="number"
                      step="0.5"
                      min="0"
                      className="form-control"
                      value={maxCarryForward}
                      onChange={(e) => setMaxCarryForward(e.target.value)}
                    />
                  </div>
                )}

                {/* Year bounds */}
                <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '1rem' }}>
                  <div className="form-group">
                    <label className="form-label">Leave Year Start Month</label>
                    <select
                      className="form-control"
                      value={startMonth}
                      onChange={(e) => setStartMonth(e.target.value)}
                    >
                      {monthNames.map((m, idx) => (
                        <option key={idx} value={idx + 1}>
                          {m}
                        </option>
                      ))}
                    </select>
                  </div>

                  <div className="form-group">
                    <label className="form-label">Leave Year End Month</label>
                    <select
                      className="form-control"
                      value={endMonth}
                      onChange={(e) => setEndMonth(e.target.value)}
                    >
                      {monthNames.map((m, idx) => (
                        <option key={idx} value={idx + 1}>
                          {m}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>

                {/* Live Policy Preview */}
                <div
                  style={{
                    background: 'rgba(99, 102, 241, 0.08)',
                    border: '1px solid rgba(99, 102, 241, 0.2)',
                    borderRadius: 'var(--radius-md)',
                    padding: '0.875rem',
                    fontSize: '0.8125rem',
                    color: 'var(--text-muted)',
                  }}
                >
                  <strong style={{ color: 'var(--accent-primary)' }}>Rule Summary: </strong>
                  Employees in <strong>{selectedAgency.name}</strong> receive{' '}
                  <strong style={{ color: '#fff' }}>{leavesPerMonth} leaves</strong> every month.{' '}
                  {carryForward
                    ? `Unused leaves roll over automatically ${parseFloat(maxCarryForward) > 0 ? `up to ${maxCarryForward} days.` : 'without ceiling.'}`
                    : 'Leaves expire at cycle end without roll over.'}
                </div>
              </div>

              <div className="modal-footer">
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={() => setShowPolicyModal(false)}
                  disabled={submitting}
                >
                  Cancel
                </button>
                <GlareButton type="submit" className="btn btn-primary" disabled={submitting}>
                  {submitting ? 'Saving Policy...' : 'Save Rule'}
                </GlareButton>
              </div>
            </form>
          </div>
        </ModalPortal>
      )}
    </div>
  );
};
