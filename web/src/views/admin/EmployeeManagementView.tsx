import React, { useState, useEffect, useRef } from 'react';
import { GlareButton } from '../../components/GlareButton';
import { DatePicker } from '../../components/DatePicker';
import { ModalPortal } from '../../components/ModalPortal';
import {
  Users,
  UserPlus,
  Upload,
  Download,
  Search,
  Building2,
  Phone,
  Mail,
  Calendar,
  Trash2,
  Edit2,
  Copy,
  Check,
  ShieldAlert,
  ExternalLink,
  Plus,
} from 'lucide-react';
import { EmployeeAvatar } from '../../components/EmployeeAvatar';
import {
  employeeApi,
  agencyApi,
  Employee,
  Agency,
} from '../../api/client';
import { useToast } from '../../components/Toast';
import { validateEmployeeEmail, validateEmployeePhone } from '../../utils/employeeValidation';

const MAX_PROFILE_PHOTO_LENGTH = 80000;
const MAX_PROFILE_PHOTO_BYTES = 100 * 1024;

const readProfilePhoto = async (file: File): Promise<string> => {
  if (!['image/jpeg', 'image/png', 'image/webp'].includes(file.type)) {
    throw new Error('Choose a JPG, PNG, or WebP image.');
  }
  if (file.size > 10 * 1024 * 1024) {
    throw new Error('Choose an image smaller than 10 MB.');
  }

  const bitmap = await createImageBitmap(file);
  const canvas = document.createElement('canvas');
  const scale = Math.min(1, 128 / Math.max(bitmap.width, bitmap.height));
  canvas.width = Math.max(1, Math.round(bitmap.width * scale));
  canvas.height = Math.max(1, Math.round(bitmap.height * scale));
  const context = canvas.getContext('2d');
  if (!context) throw new Error('Could not process this image.');
  context.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
  bitmap.close();

  for (const quality of [0.82, 0.68, 0.54, 0.4]) {
    const photo = canvas.toDataURL('image/jpeg', quality);
    const base64Payload = photo.slice(photo.indexOf(',') + 1);
    const imageBytes = Math.floor((base64Payload.length * 3) / 4) - (base64Payload.endsWith('==') ? 2 : base64Payload.endsWith('=') ? 1 : 0);
    if (photo.length <= MAX_PROFILE_PHOTO_LENGTH && imageBytes < MAX_PROFILE_PHOTO_BYTES) return photo;
  }
  throw new Error('This image could not be resized enough. Choose a different photo.');
};

export const EmployeeManagementView: React.FC = () => {
  const [employees, setEmployees] = useState<Employee[]>([]);
  const [agencies, setAgencies] = useState<Agency[]>([]);
  const [search, setSearch] = useState('');
  const [loading, setLoading] = useState(true);

  // Modal states
  const [showAddModal, setShowAddModal] = useState(false);
  const [showEditModal, setShowEditModal] = useState(false);
  const [selectedEmp, setSelectedEmp] = useState<Employee | null>(null);

  // Form states
  const [fullName, setFullName] = useState('');
  const [email, setEmail] = useState('');
  const [phone, setPhone] = useState('');
  const [emailError, setEmailError] = useState<string | null>(null);
  const [phoneError, setPhoneError] = useState<string | null>(null);
  const [agencyId, setAgencyId] = useState<number | ''>('');
  const [customAgencyName, setCustomAgencyName] = useState('');
  const [customAgencyNumber, setCustomAgencyNumber] = useState('');
  const [isNewAgency, setIsNewAgency] = useState(false);
  const [dateOfJoining, setDateOfJoining] = useState(new Date().toISOString().split('T')[0]);
  const [profilePhoto, setProfilePhoto] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [importing, setImporting] = useState(false);
  const [importSummary, setImportSummary] = useState<{
    created: number;
    credentials: { employee_name: string; username: string; default_password: string }[];
    errors: { row: number; message: string }[];
  } | null>(null);
  const importInputRef = useRef<HTMLInputElement>(null);
  const photoInputRef = useRef<HTMLInputElement>(null);

  // Credentials dialog after adding
  const [createdCredentials, setCreatedCredentials] = useState<{
    employeeName: string;
    username: string;
    defaultPassword: string;
  } | null>(null);
  const [copied, setCopied] = useState(false);

  const { showToast } = useToast();

  const handleProfilePhotoChange = async (event: React.ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = '';
    if (!file) return;
    try {
      setProfilePhoto(await readProfilePhoto(file));
    } catch (error: any) {
      showToast(error.message || 'Could not use this profile photo', 'error');
    }
  };

  useEffect(() => {
    loadAll();
  }, []);

  const loadAll = async () => {
    setLoading(true);
    try {
      const [empList, agencyList] = await Promise.all([
        employeeApi.getAll(),
        agencyApi.getAll(),
      ]);
      setEmployees(empList);
      setAgencies(agencyList);
      if (agencyList.length > 0 && !agencyId) {
        setAgencyId(agencyList[0].id);
      }
    } catch (err: any) {
      showToast(err.message || 'Failed to load employees', 'error');
    } finally {
      setLoading(false);
    }
  };

  const handleAddSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const nextEmailError = validateEmployeeEmail(email);
    const nextPhoneError = validateEmployeePhone(phone);
    setEmailError(nextEmailError);
    setPhoneError(nextPhoneError);
    if (nextEmailError || nextPhoneError) return;
    setSubmitting(true);

    try {
      const payload: any = {
        full_name: fullName.trim(),
        email: email.trim(),
        phone: phone.trim(),
        date_of_joining: dateOfJoining,
        profile_photo: profilePhoto ?? undefined,
      };

      if (isNewAgency) {
        payload.agency_name = customAgencyName.trim();
        payload.agency_number = customAgencyNumber.trim() || undefined;
      } else {
        payload.agency_id = Number(agencyId);
      }

      const res = await employeeApi.create(payload);

      showToast(`Employee ${fullName} created successfully!`, 'success');
      setShowAddModal(false);

      // Show credentials dialog so admin can copy and distribute
      setCreatedCredentials({
        employeeName: res.employee.full_name,
        username: res.initial_credentials.username,
        defaultPassword: res.initial_credentials.default_password,
      });

      // Reset form
      setFullName('');
      setEmail('');
      setPhone('');
      setProfilePhoto(null);
      setEmailError(null);
      setPhoneError(null);
      setIsNewAgency(false);
      setCustomAgencyName('');
      setCustomAgencyNumber('');

      loadAll();
    } catch (err: any) {
      showToast(err.message || 'Failed to create employee', 'error');
    } finally {
      setSubmitting(false);
    }
  };

  const handleEditSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!selectedEmp) return;
    const nextEmailError = validateEmployeeEmail(email);
    const nextPhoneError = validateEmployeePhone(phone);
    setEmailError(nextEmailError);
    setPhoneError(nextPhoneError);
    if (nextEmailError || nextPhoneError) return;
    setSubmitting(true);

    try {
      await employeeApi.update(selectedEmp.id, {
        full_name: fullName.trim(),
        email: email.trim(),
        phone: phone.trim(),
        agency_id: Number(agencyId),
        date_of_joining: dateOfJoining,
        profile_photo: profilePhoto,
      });

      showToast('Employee updated successfully', 'success');
      setShowEditModal(false);
      setSelectedEmp(null);
      loadAll();
    } catch (err: any) {
      showToast(err.message || 'Failed to update employee', 'error');
    } finally {
      setSubmitting(false);
    }
  };

  const openEdit = (emp: Employee) => {
    setSelectedEmp(emp);
    setFullName(emp.full_name);
    setEmail(emp.email);
    setPhone(emp.phone);
    setEmailError(null);
    setPhoneError(null);
    setAgencyId(emp.agency_id);
    setDateOfJoining(emp.date_of_joining);
    setProfilePhoto(emp.profile_photo || null);
    setIsNewAgency(false);
    setShowEditModal(true);
  };

  const handleDelete = async (id: number, name: string) => {
    if (!window.confirm(`Are you sure you want to deactivate employee "${name}"?`)) {
      return;
    }
    try {
      await employeeApi.delete(id);
      showToast(`Employee ${name} deactivated`, 'success');
      loadAll();
    } catch (err: any) {
      showToast(err.message || 'Failed to deactivate employee', 'error');
    }
  };

  const copyCredentials = () => {
    if (!createdCredentials) return;
    const text = `Worksy Portal Login:\nUsername: ${createdCredentials.username}\nTemporary Password: ${createdCredentials.defaultPassword}\nNote: You will be asked to change your password on first login.`;
    navigator.clipboard.writeText(text);
    setCopied(true);
    showToast('Credentials copied to clipboard!', 'info');
    setTimeout(() => setCopied(false), 2000);
  };

  const handleImportFile = async (event: React.ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = '';
    if (!file) return;

    setImporting(true);
    try {
      const result = await employeeApi.importFromExcel(file);
      setImportSummary(result);
      showToast(
        result.errors.length > 0
          ? `Imported ${result.created} employees. ${result.errors.length} rows need attention.`
          : `Imported ${result.created} employees successfully.`,
        result.errors.length > 0 ? 'info' : 'success',
      );
      await loadAll();
    } catch (err: any) {
      showToast(err.message || 'Failed to import employees', 'error');
    } finally {
      setImporting(false);
    }
  };

  const downloadImportTemplate = async () => {
    try {
      const blob = await employeeApi.downloadImportTemplate();
      const url = URL.createObjectURL(blob);
      const link = document.createElement('a');
      link.href = url;
      link.download = 'worksy-employee-import-template.xlsx';
      link.click();
      URL.revokeObjectURL(url);
    } catch (err: any) {
      showToast(err.message || 'Failed to download the import template', 'error');
    }
  };

  const downloadImportedCredentials = () => {
    if (!importSummary?.credentials.length) return;
    const quote = (value: string) => `"${value.replace(/"/g, '""')}"`;
    const rows = [
      ['Employee Name', 'Username', 'Temporary Password'],
      ...importSummary.credentials.map((credential) => [
        credential.employee_name,
        credential.username,
        credential.default_password,
      ]),
    ];
    const csv = rows.map((row) => row.map(quote).join(',')).join('\r\n');
    const url = URL.createObjectURL(new Blob([`\uFEFF${csv}`], { type: 'text/csv;charset=utf-8' }));
    const link = document.createElement('a');
    link.href = url;
    link.download = 'worksy-imported-employee-login-details.csv';
    link.click();
    URL.revokeObjectURL(url);
  };

  const filteredEmployees = employees.filter((emp) => {
    const q = search.toLowerCase();
    return (
      emp.full_name.toLowerCase().includes(q) ||
      emp.email.toLowerCase().includes(q) ||
      emp.phone.toLowerCase().includes(q) ||
      (emp.agency?.name || '').toLowerCase().includes(q)
    );
  });

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: '1.5rem' }}>
      <input
        ref={photoInputRef}
        type="file"
        accept="image/jpeg,image/png,image/webp"
        onChange={handleProfilePhotoChange}
        style={{ display: 'none' }}
      />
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
          <h2 style={{ fontSize: '1.5rem', marginBottom: '0.25rem' }}>Employee Directory</h2>
          <p style={{ color: 'var(--text-muted)', fontSize: '0.875rem' }}>
            Manage staff profiles, agency affiliations, and login accounts
          </p>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem', flexWrap: 'wrap' }}>
          <input
            ref={importInputRef}
            type="file"
            accept=".xlsx,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
            onChange={handleImportFile}
            style={{ display: 'none' }}
          />
          <button type="button" className="btn btn-secondary" onClick={downloadImportTemplate}>
            <Download size={16} /> Template
          </button>
          <button
            type="button"
            className="btn btn-secondary"
            onClick={() => importInputRef.current?.click()}
            disabled={importing}
            title="Import employees from an .xlsx workbook (maximum 5 MB)"
          >
            <Upload size={16} /> {importing ? 'Importing...' : 'Import Excel'}
          </button>
          <GlareButton
            onClick={() => {
              setFullName('');
              setEmail('');
              setPhone('');
            setProfilePhoto(null);
              setIsNewAgency(false);
              setShowAddModal(true);
            }}
            className="btn btn-primary"
          >
            <UserPlus size={16} /> Add Employee
          </GlareButton>
        </div>
      </div>

      {/* Search and Filters Bar */}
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
            placeholder="Search by name, email, phone, or agency..."
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
        </div>
        <div style={{ color: 'var(--text-dim)', fontSize: '0.875rem', whiteSpace: 'nowrap' }}>
          {filteredEmployees.length} of {employees.length} employees
        </div>
      </div>

      {/* Employee Table */}
      <div className="glass-panel" style={{ overflow: 'hidden' }}>
        <div className="data-table-wrapper">
          <table className="data-table">
            <thead>
              <tr>
                <th>Employee Name</th>
                <th>Contact Details</th>
                <th>Agency</th>
                <th>Agency #</th>
                <th>Date of Joining</th>
                <th>Status</th>
                <th style={{ textAlign: 'right' }}>Actions</th>
              </tr>
            </thead>
            <tbody>
              {filteredEmployees.length > 0 ? (
                filteredEmployees.map((emp) => (
                  <tr key={emp.id}>
                    <td>
                      <div style={{ display: 'flex', alignItems: 'center', gap: '0.75rem' }}>
                        <EmployeeAvatar name={emp.full_name} photo={emp.profile_photo} size={36} />
                        <div>
                          <div style={{ fontWeight: 600 }}>{emp.full_name}</div>
                          <div style={{ fontSize: '0.75rem', color: 'var(--text-dim)' }}>
                            Username: {emp.full_name.replace(/\s+/g, '')}
                          </div>
                        </div>
                      </div>
                    </td>
                    <td>
                      <div style={{ display: 'flex', flexDirection: 'column', gap: '0.2rem', fontSize: '0.8125rem' }}>
                        <span style={{ display: 'flex', alignItems: 'center', gap: '0.35rem', color: 'var(--text-muted)' }}>
                          <Mail size={13} /> {emp.email}
                        </span>
                        <span style={{ display: 'flex', alignItems: 'center', gap: '0.35rem', color: 'var(--text-dim)' }}>
                          <Phone size={13} /> {emp.phone}
                        </span>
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
                        {emp.agency?.name || 'Unassigned'}
                      </span>
                    </td>
                    <td>
                      <span style={{ color: 'var(--text-dim)', fontSize: '0.8125rem' }}>
                        {emp.agency?.agency_number || '—'}
                      </span>
                    </td>
                    <td>
                      <span style={{ display: 'flex', alignItems: 'center', gap: '0.35rem', fontSize: '0.8125rem' }}>
                        <Calendar size={13} color="var(--text-dim)" />
                        {new Date(emp.date_of_joining).toLocaleDateString('en-US', {
                          year: 'numeric',
                          month: 'short',
                          day: 'numeric',
                        })}
                      </span>
                    </td>
                    <td>
                      <span className={`badge ${emp.active ? 'badge-resolved' : 'badge-absent'}`}>
                        {emp.active ? 'Active' : 'Inactive'}
                      </span>
                    </td>
                    <td style={{ textAlign: 'right' }}>
                      <div style={{ display: 'inline-flex', gap: '0.5rem' }}>
                        <button
                          onClick={() => openEdit(emp)}
                          className="btn btn-ghost btn-sm"
                          title="Edit Employee"
                        >
                          <Edit2 size={15} />
                        </button>
                        <button
                          onClick={() => handleDelete(emp.id, emp.full_name)}
                          className="btn btn-ghost btn-sm"
                          style={{ color: 'var(--accent-rose)' }}
                          title="Deactivate"
                        >
                          <Trash2 size={15} />
                        </button>
                      </div>
                    </td>
                  </tr>
                ))
              ) : (
                <tr>
                  <td colSpan={7} style={{ textAlign: 'center', padding: '3rem', color: 'var(--text-dim)' }}>
                    {loading ? 'Loading employees...' : 'No employees found.'}
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      </div>

      {/* Add Employee Modal */}
      {showAddModal && (
        <ModalPortal>
          <div className="modal-content" style={{ maxWidth: '540px' }}>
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
                  <UserPlus size={20} />
                </div>
                <div>
                  <h3 style={{ fontSize: '1.125rem' }}>Add New Employee</h3>
                  <p style={{ fontSize: '0.8125rem', color: 'var(--text-muted)' }}>
                    Auto-creates user account with phone number as default password
                  </p>
                </div>
              </div>
            </div>

            <form onSubmit={handleAddSubmit} noValidate>
              <div className="modal-body">
                <div className="form-group">
                  <label className="form-label">Full Name *</label>
                  <input
                    type="text"
                    className="form-control"
                    placeholder="e.g. Rahul Sharma"
                    value={fullName}
                    onChange={(e) => setFullName(e.target.value)}
                    required
                  />
                </div>

                <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '1rem' }}>
                  <div className="form-group">
                    <label className="form-label">Email Address *</label>
                    <input
                      type="text"
                      inputMode="email"
                      className="form-control"
                      placeholder="rahul@example.com"
                      value={email}
                      aria-invalid={!!emailError}
                      aria-describedby={emailError ? 'add-email-error' : undefined}
                      onChange={(e) => {
                        const value = e.target.value;
                        setEmail(value);
                        if (emailError) setEmailError(validateEmployeeEmail(value));
                      }}
                      required
                    />
                    {emailError && <div id="add-email-error" role="alert" style={{ color: '#fca5a5', fontSize: '0.75rem', marginTop: '0.35rem' }}>{emailError}</div>}
                  </div>

                  <div className="form-group">
                    <label className="form-label">Phone Number *</label>
                    <input
                      type="tel"
                      inputMode="numeric"
                      className="form-control"
                      placeholder="e.g. 9876543210"
                      value={phone}
                      aria-invalid={!!phoneError}
                      aria-describedby={phoneError ? 'add-phone-error' : undefined}
                      onChange={(e) => {
                        const value = e.target.value;
                        setPhone(value);
                        if (phoneError) setPhoneError(validateEmployeePhone(value));
                      }}
                      required
                    />
                    {phoneError && <div id="add-phone-error" role="alert" style={{ color: '#fca5a5', fontSize: '0.75rem', marginTop: '0.35rem' }}>{phoneError}</div>}
                  </div>
                </div>

                {/* Agency Selection */}
                <div className="form-group">
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '0.35rem' }}>
                    <label className="form-label" style={{ marginBottom: 0 }}>Agency *</label>
                    <button
                      type="button"
                      onClick={() => setIsNewAgency(!isNewAgency)}
                      style={{
                        background: 'none',
                        border: 'none',
                        color: 'var(--accent-primary)',
                        fontSize: '0.8125rem',
                        cursor: 'pointer',
                        fontWeight: 600,
                      }}
                    >
                      {isNewAgency ? '← Select Existing Agency' : '+ Add New Agency On The Fly'}
                    </button>
                  </div>

                  {!isNewAgency ? (
                    <select
                      className="form-control"
                      value={agencyId}
                      onChange={(e) => setAgencyId(Number(e.target.value))}
                      required
                    >
                      {agencies.length === 0 && <option value="">No agencies available. Please create one.</option>}
                      {agencies.map((a) => (
                        <option key={a.id} value={a.id}>
                          {a.name} {a.agency_number ? `(${a.agency_number})` : ''}
                        </option>
                      ))}
                    </select>
                  ) : (
                    <div style={{ display: 'grid', gridTemplateColumns: '2fr 1fr', gap: '0.75rem' }}>
                      <input
                        type="text"
                        className="form-control"
                        placeholder="Agency Name (e.g. Vertex Solutions)"
                        value={customAgencyName}
                        onChange={(e) => setCustomAgencyName(e.target.value)}
                        required={isNewAgency}
                      />
                      <input
                        type="text"
                        className="form-control"
                        placeholder="Agency # (optional)"
                        value={customAgencyNumber}
                        onChange={(e) => setCustomAgencyNumber(e.target.value)}
                      />
                    </div>
                  )}
                </div>

                <div className="form-group" style={{ marginBottom: 0 }}>
                  <label className="form-label">Date of Joining *</label>
                  <DatePicker
                    className="form-control"
                    value={dateOfJoining}
                    onChange={setDateOfJoining}
                    required
                    ariaLabel="Date of joining"
                  />
                </div>

                <div className="form-group" style={{ marginBottom: 0, marginTop: '1rem' }}>
                  <label className="form-label">Profile Photo (Optional)</label>
                  <div style={{ display: 'flex', alignItems: 'center', gap: '0.75rem', marginBottom: '0.5rem' }}>
                    <EmployeeAvatar name={fullName || 'Employee'} photo={profilePhoto} size={48} radius={12} />
                    <button type="button" className="btn btn-secondary btn-sm" onClick={() => photoInputRef.current?.click()}>
                      <Upload size={14} /> {profilePhoto?.startsWith('data:image/') ? 'Change Image' : 'Insert Image'}
                    </button>
                    {profilePhoto && (
                      <button type="button" className="btn btn-ghost btn-sm" onClick={() => setProfilePhoto(null)}>
                        Remove
                      </button>
                    )}
                  </div>
                  <input
                    type="url"
                    className="form-control"
                    placeholder="Or paste a direct HTTPS image URL"
                    value={profilePhoto && !profilePhoto.startsWith('data:image/') ? profilePhoto : ''}
                    onChange={(event) => setProfilePhoto(event.target.value || null)}
                  />
                  <small style={{ display: 'block', color: 'var(--text-dim)', marginTop: '0.4rem' }}>
                    Paste a direct HTTPS image URL to an image under 100 KB, or insert a JPG, PNG, or WebP image. Uploaded images are resized below 100 KB.
                  </small>
                </div>
              </div>

              <div className="modal-footer">
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={() => setShowAddModal(false)}
                  disabled={submitting}
                >
                  Cancel
                </button>
                <GlareButton type="submit" className="btn btn-primary" disabled={submitting}>
                  {submitting ? 'Creating Employee...' : 'Save Employee'}
                </GlareButton>
              </div>
            </form>
          </div>
        </ModalPortal>
      )}

      {/* Edit Employee Modal */}
      {showEditModal && selectedEmp && (
        <ModalPortal>
          <div className="modal-content" style={{ maxWidth: '540px' }}>
            <div className="modal-header">
              <h3 style={{ fontSize: '1.125rem' }}>Edit Employee</h3>
            </div>

            <form onSubmit={handleEditSubmit} noValidate>
              <div className="modal-body">
                <div className="form-group">
                  <label className="form-label">Full Name</label>
                  <input
                    type="text"
                    className="form-control"
                    value={fullName}
                    onChange={(e) => setFullName(e.target.value)}
                    required
                  />
                </div>

                <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '1rem' }}>
                  <div className="form-group">
                    <label className="form-label">Email</label>
                    <input
                      type="text"
                      inputMode="email"
                      className="form-control"
                      value={email}
                      aria-invalid={!!emailError}
                      aria-describedby={emailError ? 'edit-email-error' : undefined}
                      onChange={(e) => {
                        const value = e.target.value;
                        setEmail(value);
                        if (emailError) setEmailError(validateEmployeeEmail(value));
                      }}
                      required
                    />
                    {emailError && <div id="edit-email-error" role="alert" style={{ color: '#fca5a5', fontSize: '0.75rem', marginTop: '0.35rem' }}>{emailError}</div>}
                  </div>

                  <div className="form-group">
                    <label className="form-label">Phone</label>
                    <input
                      type="tel"
                      inputMode="numeric"
                      className="form-control"
                      value={phone}
                      aria-invalid={!!phoneError}
                      aria-describedby={phoneError ? 'edit-phone-error' : undefined}
                      onChange={(e) => {
                        const value = e.target.value;
                        setPhone(value);
                        if (phoneError) setPhoneError(validateEmployeePhone(value));
                      }}
                      required
                    />
                    {phoneError && <div id="edit-phone-error" role="alert" style={{ color: '#fca5a5', fontSize: '0.75rem', marginTop: '0.35rem' }}>{phoneError}</div>}
                  </div>
                </div>

                <div className="form-group">
                  <label className="form-label">Agency</label>
                  <select
                    className="form-control"
                    value={agencyId}
                    onChange={(e) => setAgencyId(Number(e.target.value))}
                    required
                  >
                    {selectedEmp && !agencies.some((agency) => agency.id === selectedEmp.agency_id) && (
                      <option value={selectedEmp.agency_id}>
                        {selectedEmp.agency?.name || `Agency #${selectedEmp.agency_id}`}
                        {selectedEmp.agency?.agency_number ? ` (${selectedEmp.agency.agency_number})` : ' (current)'}
                      </option>
                    )}
                    {agencies.map((a) => (
                      <option key={a.id} value={a.id}>
                        {a.name}
                      </option>
                    ))}
                  </select>
                </div>

                <div className="form-group" style={{ marginBottom: 0 }}>
                  <label className="form-label">Date of Joining</label>
                  <DatePicker
                    className="form-control"
                    value={dateOfJoining}
                    onChange={setDateOfJoining}
                    required
                    ariaLabel="Date of joining"
                  />
                </div>

                <div className="form-group" style={{ marginBottom: 0, marginTop: '1rem' }}>
                  <label className="form-label">Profile Photo (Optional)</label>
                  <div style={{ display: 'flex', alignItems: 'center', gap: '0.75rem', marginBottom: '0.5rem' }}>
                    <EmployeeAvatar name={fullName || 'Employee'} photo={profilePhoto} size={48} radius={12} />
                    <button type="button" className="btn btn-secondary btn-sm" onClick={() => photoInputRef.current?.click()}>
                      <Upload size={14} /> {profilePhoto?.startsWith('data:image/') ? 'Change Image' : 'Insert Image'}
                    </button>
                    {profilePhoto && (
                      <button type="button" className="btn btn-ghost btn-sm" onClick={() => setProfilePhoto(null)}>
                        Remove
                      </button>
                    )}
                  </div>
                  <input
                    type="url"
                    className="form-control"
                    placeholder="Or paste a direct HTTPS image URL"
                    value={profilePhoto && !profilePhoto.startsWith('data:image/') ? profilePhoto : ''}
                    onChange={(event) => setProfilePhoto(event.target.value || null)}
                  />
                  <small style={{ display: 'block', color: 'var(--text-dim)', marginTop: '0.4rem' }}>
                    Paste a direct HTTPS image URL to an image under 100 KB, or insert a JPG, PNG, or WebP image. Uploaded images are resized below 100 KB.
                  </small>
                </div>
              </div>

              <div className="modal-footer">
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={() => setShowEditModal(false)}
                  disabled={submitting}
                >
                  Cancel
                </button>
                <GlareButton type="submit" className="btn btn-primary" disabled={submitting}>
                  {submitting ? 'Saving...' : 'Update Details'}
                </GlareButton>
              </div>
            </form>
          </div>
        </ModalPortal>
      )}

      {/* Generated Credentials Popup Dialog */}
      {createdCredentials && (
        <ModalPortal>
          <div className="modal-content" style={{ maxWidth: '480px' }}>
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
                  <Check size={20} />
                </div>
                <div>
                  <h3 style={{ fontSize: '1.125rem' }}>Employee Account Created</h3>
                  <p style={{ fontSize: '0.8125rem', color: 'var(--text-muted)' }}>
                    Share these login details with {createdCredentials.employeeName}
                  </p>
                </div>
              </div>
            </div>

            <div className="modal-body">
              <div
                style={{
                  background: 'rgba(255, 255, 255, 0.04)',
                  border: '1px solid var(--border-subtle)',
                  borderRadius: 'var(--radius-md)',
                  padding: '1.25rem',
                  display: 'flex',
                  flexDirection: 'column',
                  gap: '0.875rem',
                }}
              >
                <div>
                  <span style={{ fontSize: '0.75rem', color: 'var(--text-muted)', textTransform: 'uppercase', letterSpacing: '0.05em' }}>
                    Username
                  </span>
                  <div style={{ fontSize: '1.125rem', fontWeight: 600, color: 'var(--text-main)', marginTop: '0.15rem' }}>
                    <code>{createdCredentials.username}</code>
                  </div>
                </div>

                <div>
                  <span style={{ fontSize: '0.75rem', color: 'var(--text-muted)', textTransform: 'uppercase', letterSpacing: '0.05em' }}>
                    Default Password (Registered Mobile)
                  </span>
                  <div style={{ fontSize: '1.125rem', fontWeight: 600, color: 'var(--accent-cyan)', marginTop: '0.15rem' }}>
                    <code>{createdCredentials.defaultPassword}</code>
                  </div>
                </div>
              </div>

              <div
                style={{
                  marginTop: '1rem',
                  display: 'flex',
                  alignItems: 'center',
                  gap: '0.5rem',
                  fontSize: '0.8125rem',
                  color: 'var(--accent-amber)',
                  background: 'rgba(245, 158, 11, 0.1)',
                  padding: '0.75rem',
                  borderRadius: 'var(--radius-sm)',
                }}
              >
                <ShieldAlert size={16} />
                <span>
                  The employee will be required to change their password upon their very first login.
                </span>
              </div>
            </div>

            <div className="modal-footer">
              <button onClick={copyCredentials} className="btn btn-secondary">
                {copied ? <Check size={16} /> : <Copy size={16} />}
                {copied ? 'Copied!' : 'Copy Credentials'}
              </button>
              <button
                onClick={() => setCreatedCredentials(null)}
                className="btn btn-primary"
              >
                Done
              </button>
            </div>
          </div>
        </ModalPortal>
      )}

      {importSummary && (
        <ModalPortal>
          <div className="modal-content" style={{ maxWidth: '680px' }}>
            <div className="modal-header">
              <div>
                <h3 style={{ fontSize: '1.125rem' }}>Employee Import Results</h3>
                <p style={{ color: 'var(--text-muted)', fontSize: '0.8125rem' }}>
                  {importSummary.created} employee{importSummary.created === 1 ? '' : 's'} imported successfully.
                  {importSummary.errors.length > 0 && ` ${importSummary.errors.length} row${importSummary.errors.length === 1 ? '' : 's'} skipped.`}
                </p>
              </div>
            </div>
            <div className="modal-body">
              {importSummary.credentials.length > 0 && (
                <div className="glass-panel" style={{ padding: '1rem', marginBottom: importSummary.errors.length ? '1rem' : 0 }}>
                  <p style={{ fontSize: '0.875rem', marginBottom: '0.75rem' }}>
                    Download the new employees’ login details. Their temporary password is their phone number.
                  </p>
                  <button type="button" onClick={downloadImportedCredentials} className="btn btn-primary btn-sm">
                    <Download size={15} /> Download Login Details
                  </button>
                </div>
              )}
              {importSummary.errors.length > 0 && (
                <div>
                  <strong style={{ display: 'block', marginBottom: '0.5rem' }}>Rows to correct in your workbook</strong>
                  <div style={{ maxHeight: '220px', overflowY: 'auto', display: 'flex', flexDirection: 'column', gap: '0.35rem' }}>
                    {importSummary.errors.slice(0, 50).map((error) => (
                      <div key={`${error.row}-${error.message}`} style={{ color: 'var(--text-muted)', fontSize: '0.8125rem' }}>
                        Row {error.row}: {error.message}
                      </div>
                    ))}
                  </div>
                  {importSummary.errors.length > 50 && (
                    <p style={{ color: 'var(--text-dim)', fontSize: '0.75rem', marginTop: '0.5rem' }}>
                      Showing the first 50 errors.
                    </p>
                  )}
                </div>
              )}
            </div>
            <div className="modal-footer">
              <button type="button" className="btn btn-primary" onClick={() => setImportSummary(null)}>Done</button>
            </div>
          </div>
        </ModalPortal>
      )}
    </div>
  );
};
