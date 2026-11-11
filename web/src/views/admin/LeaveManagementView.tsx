import React, { useState, useEffect, useCallback } from 'react';
import { GlareButton } from '../../components/GlareButton';
import { DatePicker } from '../../components/DatePicker';
import { ModalPortal } from '../../components/ModalPortal';
import {
  PlusCircle,
  Search,
  Building2,
  FileSpreadsheet,
  Download,
  ArrowUpRight,
  ArrowDownLeft,
  Sparkles,
} from 'lucide-react';
import {
  leaveApi,
  employeeApi,
  LeaveBalance,
  Employee,
  OpeningBalanceImportPreview,
} from '../../api/client';
import { useToast } from '../../components/Toast';

const localToday = () => {
  const date = new Date();
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;
};

export const LeaveManagementView: React.FC = () => {
  const [selectedYear, setSelectedYear] = useState<number>(new Date().getFullYear());
  const [balances, setBalances] = useState<LeaveBalance[]>([]);
  const [employees, setEmployees] = useState<Employee[]>([]);
  const [search, setSearch] = useState('');
  const [loading, setLoading] = useState(true);

  // Adjustment Modal
  const [showAdjModal, setShowAdjModal] = useState(false);
  const [selectedEmpId, setSelectedEmpId] = useState<number | ''>('');
  const [adjustmentType, setAdjustmentType] = useState<'CREDIT' | 'DEBIT'>('CREDIT');
  const [amount, setAmount] = useState('1.25');
  const [remarks, setRemarks] = useState('');
  const [effectiveDate, setEffectiveDate] = useState(localToday());
  const [submitting, setSubmitting] = useState(false);

  // Existing-system balance migration
  const [showBalanceImport, setShowBalanceImport] = useState(false);
  const [balanceFile, setBalanceFile] = useState<File | null>(null);
  const [balanceAsOfDate, setBalanceAsOfDate] = useState(localToday());
  const [balancePreview, setBalancePreview] = useState<OpeningBalanceImportPreview | null>(null);
  const [previewingBalances, setPreviewingBalances] = useState(false);
  const [importingBalances, setImportingBalances] = useState(false);

  const { showToast } = useToast();

  const loadData = useCallback(async () => {
    setLoading(true);
    try {
      const [balList, empList] = await Promise.all([
        leaveApi.getAllBalances(selectedYear),
        employeeApi.getAll(),
      ]);
      setBalances(balList);
      setEmployees(empList);
      setSelectedEmpId((current) => current || empList[0]?.id || '');
    } catch (err: any) {
      showToast(err.message || 'Failed to load leave balances', 'error');
    } finally {
      setLoading(false);
    }
  }, [selectedYear, showToast]);

  useEffect(() => {
    void loadData();
  }, [loadData]);

  const handleAdjustmentSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!selectedEmpId) return;
    setSubmitting(true);

    try {
      const parsedAmount = Math.abs(parseFloat(amount));
      const finalAmount = adjustmentType === 'CREDIT' ? parsedAmount : -parsedAmount;

      await leaveApi.postAdjustment({
        employee_id: Number(selectedEmpId),
        amount: finalAmount,
        date: effectiveDate,
        year: selectedYear,
        remarks: remarks.trim() || undefined,
      });

      showToast(`Leave adjustment of ${finalAmount > 0 ? `+${finalAmount}` : finalAmount} days applied!`, 'success');
      setShowAdjModal(false);
      setRemarks('');
      setAmount('1.25');
      loadData();
    } catch (err: any) {
      showToast(err.message || 'Failed to apply adjustment', 'error');
    } finally {
      setSubmitting(false);
    }
  };

  const handleDownloadBalanceTemplate = async () => {
    try {
      const blob = await leaveApi.downloadOpeningBalanceTemplate();
      const url = URL.createObjectURL(blob);
      const link = document.createElement('a');
      link.href = url;
      link.download = 'worksy-existing-leave-balances.xlsx';
      link.click();
      window.setTimeout(() => URL.revokeObjectURL(url), 1000);
    } catch (err: any) {
      showToast(err.message || 'Failed to download the balance template', 'error');
    }
  };

  const handlePreviewBalanceImport = async () => {
    if (!balanceFile) {
      showToast('Choose the completed balance workbook first.', 'error');
      return;
    }
    setPreviewingBalances(true);
    try {
      const preview = await leaveApi.previewOpeningBalanceImport(balanceFile, balanceAsOfDate);
      setBalancePreview(preview);
      if (preview.error_count > 0) {
        showToast(`Preview found ${preview.error_count} row${preview.error_count === 1 ? '' : 's'} to fix.`, 'error');
      }
    } catch (err: any) {
      setBalancePreview(null);
      showToast(err.message || 'Could not preview the balance workbook', 'error');
    } finally {
      setPreviewingBalances(false);
    }
  };

  const handleImportOpeningBalances = async () => {
    if (!balancePreview || balancePreview.error_count > 0 || balancePreview.valid_rows === 0) return;
    setImportingBalances(true);
    try {
      const rows = balancePreview.rows
        .filter((row) => !row.error && row.employee_id !== undefined && row.opening_balance !== undefined)
        .map((row) => ({ employee_id: row.employee_id!, balance: row.opening_balance! }));
      const result = await leaveApi.importOpeningBalances({ as_of_date: balanceAsOfDate, balances: rows });
      showToast(`Imported balances for ${result.imported} employees.`, 'success');
      setShowBalanceImport(false);
      setBalanceFile(null);
      setBalancePreview(null);
      await loadData();
    } catch (err: any) {
      showToast(err.message || 'Failed to import balances', 'error');
    } finally {
      setImportingBalances(false);
    }
  };

  const filteredBalances = balances.filter((b) => {
    const q = search.toLowerCase();
    return (
      (b.employee_name || '').toLowerCase().includes(q) ||
      (b.agency_name || '').toLowerCase().includes(q)
    );
  });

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
          <h2 style={{ fontSize: '1.5rem', marginBottom: '0.25rem' }}>Leave Engine & Balances</h2>
          <p style={{ color: 'var(--text-muted)', fontSize: '0.875rem' }}>
            Live accrual calculations, carry forward tracking, and manual adjustments
          </p>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', flexWrap: 'wrap', gap: '0.75rem' }}>
          <select
            className="form-control"
            style={{ width: '145px', minWidth: '145px', flexShrink: 0 }}
            value={selectedYear}
            onChange={(e) => setSelectedYear(parseInt(e.target.value))}
          >
            {[2024, 2025, 2026, 2027].map((y) => (
              <option key={y} value={y}>
                Year {y}
              </option>
            ))}
          </select>

          <button
            onClick={() => {
              setBalanceAsOfDate(localToday());
              setBalanceFile(null);
              setBalancePreview(null);
              setShowBalanceImport(true);
            }}
            className="btn btn-secondary"
          >
            <FileSpreadsheet size={16} /> Import Existing Balances
          </button>

          <GlareButton
            onClick={() => {
              setAdjustmentType('CREDIT');
              setAmount('1.25');
              setRemarks('');
              setShowAdjModal(true);
            }}
            className="btn btn-primary"
          >
            <PlusCircle size={16} /> Manual Leave Adjustment
          </GlareButton>
        </div>
      </div>

      {/* Info Notice Box */}
      <div
        style={{
          background: 'rgba(99, 102, 241, 0.08)',
          border: '1px solid rgba(99, 102, 241, 0.25)',
          borderRadius: 'var(--radius-md)',
          padding: '1rem 1.25rem',
          display: 'flex',
          alignItems: 'center',
          gap: '0.875rem',
          fontSize: '0.875rem',
        }}
      >
        <Sparkles size={20} color="var(--accent-primary)" style={{ flexShrink: 0 }} />
        <div>
          <span style={{ fontWeight: 600, color: 'var(--text-main)' }}>
            Agency Accrual Rule Engine:
          </span>{' '}
          <span style={{ color: 'var(--text-muted)' }}>
            Leaves accrue monthly based on each employee's agency policy (e.g. 1.25 leaves/mo). Unused leaves carry forward according to agency settings. You can enter manual adjustments anytime for past balances or compensatory credits.
          </span>
        </div>
      </div>

      {/* Search Bar */}
      <div className="glass-panel" style={{ padding: '1rem', display: 'flex', gap: '1rem', alignItems: 'center' }}>
        <div style={{ position: 'relative', flex: 1 }}>
          <Search
            size={18}
            style={{
              position: 'absolute',
              left: '0.875rem',
              top: '50%',
              transform: 'translateY(-50%)',
              color: 'var(--text-dim)',
            }}
          />
          <input
            type="text"
            className="form-control"
            style={{ paddingLeft: '2.5rem' }}
            placeholder="Search by employee or agency name..."
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
        </div>
        <div style={{ color: 'var(--text-dim)', fontSize: '0.875rem', whiteSpace: 'nowrap' }}>
          {filteredBalances.length} employees listed
        </div>
      </div>

      {/* Leave Balances Table */}
      <div className="glass-panel" style={{ overflow: 'hidden' }}>
        <div className="data-table-wrapper">
          <table className="data-table">
            <thead>
              <tr>
                <th>Employee</th>
                <th>Agency</th>
                <th>Rate / Mo</th>
                <th style={{ textAlign: 'right' }}>Total Accrued</th>
                <th style={{ textAlign: 'right' }}>Carry Forward</th>
                <th style={{ textAlign: 'right' }}>Adjustments</th>
                <th style={{ textAlign: 'right' }}>Leaves Taken</th>
                <th style={{ textAlign: 'right' }}>Available Balance</th>
              </tr>
            </thead>
            <tbody>
              {filteredBalances.length > 0 ? (
                filteredBalances.map((item) => {
                  const bal = item.balance ?? (item as any).available_balance ?? 0;
                  const accrued = item.total_accrued ?? 0;
                  const carry = item.carry_forward ?? 0;
                  const adj = item.manual_adjustments ?? (item as any).total_adjustments ?? 0;
                  const taken = item.leaves_taken ?? (item as any).total_deducted ?? 0;
                  const isPositive = bal > 0;
                  const isZero = bal === 0;

                  return (
                    <tr key={item.employee_id}>
                      <td>
                        <div style={{ fontWeight: 600 }}>{item.employee_name}</div>
                        <div style={{ fontSize: '0.75rem', color: 'var(--text-dim)' }}>
                          Joined: {item.date_of_joining || '—'}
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
                          <Building2 size={12} />
                          {item.agency_name || 'Unassigned'}
                        </span>
                      </td>
                      <td>
                        <span style={{ fontWeight: 500, color: 'var(--accent-cyan)' }}>
                          {item.leaves_per_month ? `${item.leaves_per_month} / mo` : '—'}
                        </span>
                      </td>
                      <td style={{ textAlign: 'right', color: 'var(--text-muted)' }}>
                        +{accrued.toFixed(2)}
                      </td>
                      <td style={{ textAlign: 'right', color: 'var(--text-muted)' }}>
                        +{carry.toFixed(2)}
                      </td>
                      <td style={{ textAlign: 'right' }}>
                        <span
                          style={{
                            color:
                              adj > 0
                                ? '#34d399'
                                : adj < 0
                                ? '#fb7185'
                                : 'var(--text-dim)',
                            fontWeight: adj !== 0 ? 600 : 400,
                          }}
                        >
                          {adj > 0 ? `+${adj.toFixed(2)}` : adj.toFixed(2)}
                        </span>
                      </td>
                      <td style={{ textAlign: 'right', color: '#fb7185', fontWeight: 600 }}>
                        -{taken.toFixed(2)}
                      </td>
                      <td style={{ textAlign: 'right' }}>
                        <span
                          className="badge"
                          style={{
                            background: isPositive
                              ? 'rgba(16, 185, 129, 0.2)'
                              : isZero
                              ? 'rgba(245, 158, 11, 0.2)'
                              : 'rgba(244, 63, 94, 0.2)',
                            color: isPositive ? '#34d399' : isZero ? '#fbbf24' : '#fb7185',
                            border: `1px solid ${isPositive ? 'rgba(16, 185, 129, 0.4)' : isZero ? 'rgba(245, 158, 11, 0.4)' : 'rgba(244, 63, 94, 0.4)'}`,
                            fontSize: '0.875rem',
                            padding: '0.35rem 0.75rem',
                          }}
                        >
                          {bal.toFixed(2)} Days
                        </span>
                      </td>
                    </tr>
                  );
                })
              ) : (
                <tr>
                  <td colSpan={8} style={{ textAlign: 'center', padding: '3rem', color: 'var(--text-dim)' }}>
                    {loading ? 'Calculating balances...' : 'No balance data found.'}
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      </div>

      {/* Existing balance migration modal */}
      {showBalanceImport && (
        <ModalPortal>
          <div className="modal-content" style={{ maxWidth: '820px', maxHeight: 'calc(100vh - 2rem)', overflowY: 'auto' }}>
            <div className="modal-header">
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.75rem' }}>
                <div
                  style={{
                    width: '38px',
                    height: '38px',
                    borderRadius: '10px',
                    background: 'rgba(6, 182, 212, 0.14)',
                    color: 'var(--accent-cyan)',
                    display: 'grid',
                    placeItems: 'center',
                  }}
                >
                  <FileSpreadsheet size={19} />
                </div>
                <div>
                  <h3 style={{ fontSize: '1.125rem' }}>Import Existing Leave Balances</h3>
                  <p style={{ color: 'var(--text-muted)', fontSize: '0.8125rem' }}>
                    Bring over current balances from your previous system
                  </p>
                </div>
              </div>
            </div>

            <div className="modal-body">
              <div
                style={{
                  padding: '0.875rem 1rem',
                  marginBottom: '1rem',
                  borderRadius: 'var(--radius-md)',
                  border: '1px solid rgba(6, 182, 212, 0.24)',
                  background: 'rgba(6, 182, 212, 0.07)',
                  color: 'var(--text-muted)',
                  fontSize: '0.8125rem',
                }}
              >
                This imports each employee’s remaining balance as a one-time snapshot. Worksy reconciles its ledger to the supplied balance and won’t accrue months already covered by the selected date. This import is one-time per employee.
              </div>

              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: '1rem', flexWrap: 'wrap', marginBottom: '1rem' }}>
                <div style={{ color: 'var(--text-muted)', fontSize: '0.8125rem' }}>
                Download the two-column template with active employees’ full names, then enter each person’s remaining leave balance. Worksy matches the full name to the employee record during preview.
                </div>
                <button type="button" className="btn btn-secondary" onClick={handleDownloadBalanceTemplate}>
                  <Download size={15} /> Download Template
                </button>
              </div>

              <div style={{ display: 'grid', gridTemplateColumns: 'minmax(180px, 0.7fr) minmax(280px, 1.3fr)', gap: '1rem', alignItems: 'end' }}>
                <div className="form-group" style={{ marginBottom: 0 }}>
                  <label className="form-label" htmlFor="balance-as-of-date">Balances accurate as of *</label>
                  <DatePicker
                    id="balance-as-of-date"
                    className="form-control"
                    value={balanceAsOfDate}
                    onChange={(date) => {
                      setBalanceAsOfDate(date);
                      setBalancePreview(null);
                    }}
                    required
                    ariaLabel="Balances accurate as of date"
                  />
                </div>
                <div className="form-group" style={{ marginBottom: 0 }}>
                  <label className="form-label" htmlFor="opening-balance-file">Completed balance workbook (.xlsx) *</label>
                  <input
                    id="opening-balance-file"
                    type="file"
                    className="form-control"
                    accept=".xlsx,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
                    onChange={(event) => {
                      setBalanceFile(event.target.files?.[0] || null);
                      setBalancePreview(null);
                    }}
                  />
                </div>
              </div>

              <div style={{ display: 'flex', justifyContent: 'flex-end', marginTop: '1rem' }}>
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={handlePreviewBalanceImport}
                  disabled={!balanceFile || previewingBalances}
                >
                  {previewingBalances ? 'Checking workbook…' : 'Preview Balances'}
                </button>
              </div>

              {balancePreview && (
                <div style={{ marginTop: '1.25rem' }}>
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: '1rem', flexWrap: 'wrap', marginBottom: '0.75rem' }}>
                    <div>
                      <strong style={{ color: 'var(--text-main)' }}>Import preview</strong>
                      <div style={{ color: 'var(--text-muted)', fontSize: '0.8125rem' }}>
                        {balancePreview.valid_rows} valid · {balancePreview.error_count} errors · as of {balancePreview.as_of_date}
                      </div>
                    </div>
                    {balancePreview.error_count > 0 && (
                      <span style={{ color: '#fb7185', fontSize: '0.8125rem' }}>Fix all errors in Excel and preview again.</span>
                    )}
                  </div>
                  <div className="data-table-wrapper" style={{ maxHeight: '300px', overflow: 'auto', border: '1px solid var(--border-subtle)', borderRadius: 'var(--radius-md)' }}>
                    <table className="data-table" style={{ minWidth: '680px' }}>
                      <thead>
                        <tr>
                          <th>Employee</th>
                          <th style={{ textAlign: 'right' }}>Old System Balance</th>
                          <th style={{ textAlign: 'right' }}>Worksy Balance</th>
                          <th style={{ textAlign: 'right' }}>Reconciliation</th>
                          <th>Validation</th>
                        </tr>
                      </thead>
                      <tbody>
                        {balancePreview.rows.map((row) => (
                          <tr key={`${row.row}-${row.employee_id ?? 'error'}`}>
                            <td>
                              <div style={{ fontWeight: 600 }}>{row.employee_name || `Excel row ${row.row}`}</div>
                              {row.agency_name && <div style={{ color: 'var(--text-dim)', fontSize: '0.75rem' }}>{row.agency_name}</div>}
                            </td>
                            <td style={{ textAlign: 'right' }}>{row.opening_balance === undefined ? '—' : `${row.opening_balance.toFixed(2)} days`}</td>
                            <td style={{ textAlign: 'right' }}>{row.current_ledger_balance === undefined ? '—' : `${row.current_ledger_balance.toFixed(2)} days`}</td>
                            <td style={{ textAlign: 'right', color: row.adjustment === undefined ? 'var(--text-muted)' : row.adjustment >= 0 ? '#34d399' : '#fb7185' }}>
                              {row.adjustment === undefined ? '—' : `${row.adjustment >= 0 ? '+' : ''}${row.adjustment.toFixed(2)}`}
                            </td>
                            <td style={{ color: row.error ? '#fb7185' : '#34d399', fontSize: '0.8125rem' }}>
                              {row.error || 'Ready'}
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                </div>
              )}
            </div>

            <div className="modal-footer">
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() => setShowBalanceImport(false)}
                disabled={importingBalances}
              >
                Cancel
              </button>
              <button
                type="button"
                className="btn btn-primary"
                onClick={handleImportOpeningBalances}
                disabled={!balancePreview || balancePreview.error_count > 0 || balancePreview.valid_rows === 0 || importingBalances}
              >
                {importingBalances ? 'Importing…' : `Import ${balancePreview?.valid_rows || 0} Balances`}
              </button>
            </div>
          </div>
        </ModalPortal>
      )}

      {/* Manual Leave Adjustment Modal */}
      {showAdjModal && (
        <ModalPortal>
          <div className="modal-content" style={{ maxWidth: '500px' }}>
            <div className="modal-header">
              <div style={{ display: 'flex', alignItems: 'center', gap: '0.625rem' }}>
                <div
                  style={{
                    width: '36px',
                    height: '36px',
                    borderRadius: '8px',
                    background: 'rgba(99, 102, 241, 0.15)',
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    color: 'var(--accent-primary)',
                  }}
                >
                  <PlusCircle size={20} />
                </div>
                <div>
                  <h3 style={{ fontSize: '1.125rem' }}>Manual Leave Adjustment</h3>
                  <p style={{ fontSize: '0.8125rem', color: 'var(--text-muted)' }}>
                    Credit or debit leave days for historical adjustments or compensatory leaves
                  </p>
                </div>
              </div>
            </div>

            <form onSubmit={handleAdjustmentSubmit}>
              <div className="modal-body">
                {/* Employee select */}
                <div className="form-group">
                  <label className="form-label">Employee *</label>
                  <select
                    className="form-control"
                    value={selectedEmpId}
                    onChange={(e) => setSelectedEmpId(Number(e.target.value))}
                    required
                  >
                    {employees.map((e) => (
                      <option key={e.id} value={e.id}>
                        {e.full_name} ({e.agency?.name || 'No agency'})
                      </option>
                    ))}
                  </select>
                </div>

                {/* Adjustment Type */}
                <div className="form-group">
                  <label className="form-label">Adjustment Type</label>
                  <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '0.75rem' }}>
                    <button
                      type="button"
                      onClick={() => setAdjustmentType('CREDIT')}
                      style={{
                        padding: '0.625rem',
                        borderRadius: 'var(--radius-md)',
                        border: '1px solid',
                        borderColor: adjustmentType === 'CREDIT' ? '#10b981' : 'var(--border-subtle)',
                        background: adjustmentType === 'CREDIT' ? 'rgba(16, 185, 129, 0.15)' : 'var(--bg-input)',
                        color: adjustmentType === 'CREDIT' ? '#34d399' : 'var(--text-muted)',
                        fontWeight: 600,
                        fontSize: '0.875rem',
                        cursor: 'pointer',
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        gap: '0.35rem',
                      }}
                    >
                      <ArrowUpRight size={16} /> Credit (+)
                    </button>
                    <button
                      type="button"
                      onClick={() => setAdjustmentType('DEBIT')}
                      style={{
                        padding: '0.625rem',
                        borderRadius: 'var(--radius-md)',
                        border: '1px solid',
                        borderColor: adjustmentType === 'DEBIT' ? '#f43f5e' : 'var(--border-subtle)',
                        background: adjustmentType === 'DEBIT' ? 'rgba(244, 63, 94, 0.15)' : 'var(--bg-input)',
                        color: adjustmentType === 'DEBIT' ? '#fb7185' : 'var(--text-muted)',
                        fontWeight: 600,
                        fontSize: '0.875rem',
                        cursor: 'pointer',
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        gap: '0.35rem',
                      }}
                    >
                      <ArrowDownLeft size={16} /> Debit (-)
                    </button>
                  </div>
                </div>

                <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '1rem' }}>
                  <div className="form-group">
                    <label className="form-label">Days Amount (e.g. 1.25, 2.0) *</label>
                    <input
                      type="number"
                      step="0.05"
                      min="0.05"
                      max="100"
                      className="form-control"
                      value={amount}
                      onChange={(e) => setAmount(e.target.value)}
                      required
                    />
                  </div>

                  <div className="form-group">
                    <label className="form-label">Effective Date *</label>
                    <DatePicker
                      className="form-control"
                      value={effectiveDate}
                      onChange={setEffectiveDate}
                      required
                      ariaLabel="Effective date"
                    />
                  </div>
                </div>

                <div className="form-group" style={{ marginBottom: 0 }}>
                  <label className="form-label">Reason / Remarks *</label>
                  <input
                    type="text"
                    className="form-control"
                    placeholder="e.g. Opening balance from legacy app / compensatory off"
                    value={remarks}
                    onChange={(e) => setRemarks(e.target.value)}
                    required
                  />
                </div>
              </div>

              <div className="modal-footer">
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={() => setShowAdjModal(false)}
                  disabled={submitting}
                >
                  Cancel
                </button>
                <GlareButton type="submit" className="btn btn-primary" disabled={submitting}>
                  {submitting ? 'Applying...' : 'Apply Adjustment'}
                </GlareButton>
              </div>
            </form>
          </div>
        </ModalPortal>
      )}
    </div>
  );
};
