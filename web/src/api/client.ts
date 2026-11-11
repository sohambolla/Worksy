// API client and type definitions for Worksy

export interface User {
  id: number;
  username: string;
  role: 'ADMIN' | 'EMPLOYEE';
  must_change_password: boolean;
  employee_id: number | null;
  employee?: Employee;
}

export interface Agency {
  id: number;
  name: string;
  agency_number: string | null;
  manager_email?: string | null;
  active: boolean;
  leave_policies?: AgencyLeavePolicy[];
  created_at: string;
}

export interface AgencyLeavePolicy {
  id: number;
  agency_id: number;
  leaves_per_month: number;
  paid_leave_deduction_days: number;
  allow_negative_balance: boolean;
  leave_year_start_month: number;
  leave_year_end_month: number;
  carry_forward: boolean;
  max_carry_forward: number;
  active: boolean;
}

export interface Employee {
  id: number;
  full_name: string;
  email: string;
  phone: string;
  agency_id: number;
  agency?: Agency;
  date_of_joining: string;
  profile_photo?: string | null;
  active: boolean;
  created_at: string;
}

export type AttendanceStatus = 'PRESENT' | 'ON_SITE' | 'PAID_LEAVE' | 'ABSENT' | 'HALF_DAY' | 'HOLIDAY';

export interface AttendanceRecord {
  id: number;
  employee_id: number;
  date: string;
  status: AttendanceStatus;
  marked_by: string | null;
  remarks: string | null;
  created_at?: string;
  updated_at?: string;
  employee?: Employee;
}

export interface AttendanceByDateRecord {
  employee_id: number;
  employee_name: string;
  agency_name: string;
  date: string;
  status: AttendanceStatus | null;
  record_id: number | null;
  remarks?: string | null;
}

export interface AttendanceByDateResponse {
  date: string;
  total_employees: number;
  present: number;
  absent: number;
  half_day: number;
  paid_leave: number;
  on_site: number;
  holiday: number;
  unmarked: number;
  records: AttendanceByDateRecord[];
}

export interface LeaveBalance {
  employee_id: number;
  employee_name?: string;
  agency_name?: string;
  date_of_joining?: string;
  leaves_per_month?: number;
  year: number;
  total_accrued: number;
  carry_forward: number;
  manual_adjustments: number;
  leaves_taken: number;
  balance: number;
  transactions?: LeaveBalanceTransaction[];
}

export interface LeaveBalanceTransaction {
  id: number;
  employee_id: number;
  type: 'ACCRUAL' | 'DEDUCTION' | 'ADJUSTMENT' | 'CARRY_FORWARD' | 'OPENING_BALANCE';
  amount: number;
  date: string;
  year: number;
  remarks?: string | null;
  created_at?: string;
}

export interface OpeningBalanceImportRow {
  row: number;
  employee_id?: number;
  employee_name?: string;
  agency_name?: string;
  opening_balance?: number;
  current_ledger_balance?: number;
  adjustment?: number;
  error?: string;
}

export interface OpeningBalanceImportPreview {
  as_of_date: string;
  total_rows: number;
  valid_rows: number;
  error_count: number;
  rows: OpeningBalanceImportRow[];
}

export type FlagStatus = 'OPEN' | 'UNDER_REVIEW' | 'RESOLVED';

export interface AttendanceFlag {
  id: number;
  employee_id: number;
  date: string;
  reason: string;
  status: FlagStatus;
  resolution_note: string | null;
  resolved_by: string | null;
  resolved_at: string | null;
  created_at: string;
  employee?: Employee;
}

const SERVER_URL_KEY = 'worksy_server_url';

// Auth material stays in memory and is discarded when the WebView/app process ends.
let activeToken: string | null = null;
let activeUser: User | null = null;

const clearLegacyAuthStorage = () => {
  if (typeof localStorage === 'undefined') return;
  localStorage.removeItem('worksy_token');
  localStorage.removeItem('worksy_user');
};

clearLegacyAuthStorage();

const configuredApiBase = (import.meta.env.VITE_API_BASE_URL || '').trim().replace(/\/+$/, '');

const isElectronDesktop = (): boolean =>
  typeof navigator !== 'undefined' && /Electron/i.test(navigator.userAgent);

const readBundledApiBase = (): string => {
  if (typeof window === 'undefined' || !isElectronDesktop()) return '';
  return new URLSearchParams(window.location.search).get('apiBase')?.trim().replace(/\/+$/, '') || '';
};

const bundledApiBase = readBundledApiBase();
if (bundledApiBase) {
  try {
    localStorage.setItem(SERVER_URL_KEY, bundledApiBase);
  } catch {
    // The current backend URL is also used directly as the default below.
  }
}

export const DEFAULT_SERVER_URL = bundledApiBase || configuredApiBase || 'http://localhost:5000';

export const getStoredServerUrl = (): string => {
  return localStorage.getItem(SERVER_URL_KEY) || DEFAULT_SERVER_URL;
};

export const setStoredServerUrl = (url: string) => {
  if (url && url.trim()) {
    localStorage.setItem(SERVER_URL_KEY, url.trim().replace(/\/+$/, ''));
  } else {
    localStorage.removeItem(SERVER_URL_KEY);
  }
};

export const getStoredToken = (): string | null => activeToken;
export const getStoredUser = (): User | null => activeUser;

export const setAuthSession = (token: string, user: User) => {
  activeToken = token;
  activeUser = user;
};

export const setStoredUser = (user: User) => {
  activeUser = user;
};

export const clearAuthSession = () => {
  activeToken = null;
  activeUser = null;
  clearLegacyAuthStorage();
};

export const getApiBase = (): string => {
  if (typeof window !== 'undefined') {
    if (isElectronDesktop()) {
      return getStoredServerUrl();
    }
    const isCapacitor =
      (window as any).Capacitor !== undefined ||
      window.location.protocol === 'capacitor:' ||
      (window.location.hostname === 'localhost' && !window.location.port);
    if (isCapacitor) {
      return getStoredServerUrl();
    }
  }
  return configuredApiBase;
};

export async function apiRequest<T = any>(
  path: string,
  options: RequestInit = {}
): Promise<T> {
  const token = getStoredToken();
  const isFormData = typeof FormData !== 'undefined' && options.body instanceof FormData;
  const headers: Record<string, string> = {
    ...(isFormData ? {} : { 'Content-Type': 'application/json' }),
    ...(options.headers as Record<string, string>),
  };

  if (token) {
    headers['Authorization'] = `Bearer ${token}`;
  }

  const base = getApiBase();
  const fullUrl = path.startsWith('http://') || path.startsWith('https://')
    ? path
    : `${base}${path.startsWith('/') ? path : '/' + path}`;

  const res = await fetch(fullUrl, {
    ...options,
    headers,
  });

  if (res.status === 401 && !path.includes('/login')) {
    clearAuthSession();
    throw new Error('Session expired. Please log in again.');
  }

  const data = await res.json().catch(() => ({}));

  if (!res.ok) {
    const errorMsg = Array.isArray(data.message) ? data.message.join(', ') : data.message || 'Request failed';
    throw new Error(errorMsg);
  }

  return data as T;
}

const toArray = <T>(response: unknown, collectionKeys: string[] = []): T[] => {
  if (Array.isArray(response)) return response as T[];
  if (!response || typeof response !== 'object') return [];

  const value = response as Record<string, unknown>;
  const candidateKeys = [...collectionKeys, 'data', 'items', 'results', 'result', 'rows'];
  for (const key of candidateKeys) {
    if (Array.isArray(value[key])) return value[key] as T[];
    if (value[key] && typeof value[key] === 'object') {
      const nested = value[key] as Record<string, unknown>;
      for (const nestedKey of candidateKeys) {
        if (Array.isArray(nested[nestedKey])) return nested[nestedKey] as T[];
      }
    }
  }
  return [];
};

// Auth API
export const authApi = {
  login: (username: string, password: string) =>
    apiRequest<{
      access_token: string;
      must_change_password?: boolean;
      user: Omit<User, 'must_change_password'> & { must_change_password?: boolean };
    }>('/api/auth/login', {
      method: 'POST',
      body: JSON.stringify({ username, password }),
    }),
  changePassword: (current_password: string, new_password: string) =>
    apiRequest<{ message: string }>('/api/auth/change-password', {
      method: 'PUT',
      body: JSON.stringify({ current_password, new_password }),
    }),
  profile: () => apiRequest<User>('/api/auth/profile'),
};

// Agencies API
export const agencyApi = {
  getAll: async () => toArray<Agency>(await apiRequest<unknown>('/api/agencies'), ['agencies']),
  search: async (q: string) => toArray<Agency>(await apiRequest<unknown>(`/api/agencies/search?q=${encodeURIComponent(q)}`), ['agencies']),
  create: (name: string, agency_number?: string) =>
    apiRequest<Agency>('/api/agencies', {
      method: 'POST',
      body: JSON.stringify({ name, agency_number }),
    }),
  update: (id: number, data: Partial<Agency>) =>
    apiRequest<Agency>(`/api/agencies/${id}`, {
      method: 'PUT',
      body: JSON.stringify(data),
    }),
  delete: (id: number) =>
    apiRequest<{ message: string }>(`/api/agencies/${id}`, {
      method: 'DELETE',
    }),
  savePolicy: (policy: Partial<AgencyLeavePolicy>) =>
    apiRequest<AgencyLeavePolicy>('/api/agencies/policies', {
      method: 'POST',
      body: JSON.stringify(policy),
    }),
  getAllPolicies: async () => toArray<AgencyLeavePolicy>(await apiRequest<unknown>('/api/agencies/policies/all'), ['policies']),
  getPolicy: (agencyId: number) => apiRequest<AgencyLeavePolicy>(`/api/agencies/${agencyId}/policy`),
};

// Employees API
export const employeeApi = {
  getAll: async () => toArray<Employee>(await apiRequest<unknown>('/api/employees'), ['employees']),
  search: async (q: string) => toArray<Employee>(await apiRequest<unknown>(`/api/employees/search?q=${encodeURIComponent(q)}`), ['employees']),
  importFromExcel: (file: File) => {
    const formData = new FormData();
    formData.append('file', file);
    return apiRequest<{
      created: number;
      credentials: { employee_name: string; username: string; default_password: string }[];
      errors: { row: number; message: string }[];
    }>('/api/employees/import', { method: 'POST', body: formData });
  },
  downloadImportTemplate: async () => {
    const token = getStoredToken();
    const headers: Record<string, string> = {};
    if (token) headers.Authorization = `Bearer ${token}`;
    const response = await fetch(`${getApiBase()}/api/employees/import-template`, { headers });
    if (!response.ok) {
      const data = await response.json().catch(() => ({}));
      throw new Error(data.message || 'Failed to download the employee template');
    }
    return response.blob();
  },
  create: (data: {
    full_name: string;
    email: string;
    phone: string;
    agency_id?: number;
    agency_name?: string;
    agency_number?: string;
    date_of_joining: string;
    profile_photo?: string;
  }) =>
    apiRequest<{
      employee: Employee;
      user: { id: number; username: string; role: 'EMPLOYEE' };
      initial_credentials: { username: string; default_password: string };
    }>('/api/employees', {
      method: 'POST',
      body: JSON.stringify(data),
    }),
  update: (id: number, data: Partial<Employee>) =>
    apiRequest<Employee>(`/api/employees/${id}`, {
      method: 'PUT',
      body: JSON.stringify(data),
    }),
  delete: (id: number) =>
    apiRequest<{ success: boolean }>(`/api/employees/${id}`, {
      method: 'DELETE',
    }),
};

// Attendance API
export const attendanceApi = {
  getByDate: (date: string) => apiRequest<AttendanceByDateResponse>(`/api/attendance/date/${date}`),
  markBatch: (date: string, records: { employee_id: number; status: AttendanceStatus; remarks?: string }[]) =>
    apiRequest<AttendanceRecord[]>('/api/attendance/mark', {
      method: 'POST',
      body: JSON.stringify({ date, records }),
    }),
  deleteRecord: (recordId: number) =>
    apiRequest<{ message: string; record_id: number }>(`/api/attendance/record/${recordId}`, {
      method: 'DELETE',
    }),
  getMonthSummary: (year: number, month: number) =>
    apiRequest<{
      year: number;
      month: number;
      days_in_month: number;
      dates: string[];
      total_employees: number;
      days: {
        date: string;
        present: number;
        paid_leave: number;
        on_site: number;
        absent: number;
        half_day: number;
        holiday: number;
        marked: number;
        total: number;
      }[];
      employees: {
        id: number;
        full_name: string;
        agency_name: string;
        stats: { present: number; paid_leave: number; on_site: number; absent: number; half_day: number; holiday: number };
        records: Record<string, AttendanceStatus>;
      }[];
    }>(`/api/attendance/month-summary?year=${year}&month=${month}`),
  getEmployeeMonthly: (employeeId: number, year: number, month: number) =>
    apiRequest<{
      employee_id: number;
      year: number;
      month: number;
      stats?: { present: number; paid_leave: number; on_site: number; absent: number; half_day: number; holiday: number };
      summary?: { present: number; paid_leave: number; on_site: number; absent: number; half_day: number; holiday: number; total_days: number };
      records: AttendanceRecord[];
    }>(`/api/attendance/employee/${employeeId}/monthly?year=${year}&month=${month}`),
};

// Leaves API
export const leaveApi = {
  getBalance: (employeeId: number, year?: number) =>
    apiRequest<LeaveBalance>(`/api/leaves/balance/${employeeId}${year ? `?year=${year}` : ''}`),
  getAllBalances: (year?: number) =>
    apiRequest<unknown>(`/api/leaves/all-balances${year ? `?year=${year}` : ''}`)
      .then((response) => toArray<LeaveBalance>(response, ['balances', 'employees'])),
  downloadOpeningBalanceTemplate: async () => {
    const token = getStoredToken();
    const headers: Record<string, string> = {};
    if (token) headers.Authorization = `Bearer ${token}`;
    const response = await fetch(`${getApiBase()}/api/leaves/opening-balances/template`, { headers });
    if (!response.ok) {
      const data = await response.json().catch(() => ({}));
      throw new Error(data.message || 'Failed to download the balance template');
    }
    return response.blob();
  },
  previewOpeningBalanceImport: (file: File, asOfDate: string) => {
    const formData = new FormData();
    formData.append('file', file);
    formData.append('as_of_date', asOfDate);
    return apiRequest<OpeningBalanceImportPreview>('/api/leaves/opening-balances/preview', {
      method: 'POST',
      body: formData,
    });
  },
  importOpeningBalances: (data: { as_of_date: string; balances: { employee_id: number; balance: number }[] }) =>
    apiRequest<{ imported: number; as_of_date: string }>('/api/leaves/opening-balances/import', {
      method: 'POST',
      body: JSON.stringify(data),
    }),
  postAdjustment: (data: { employee_id: number; amount: number; date: string; year: number; remarks?: string }) =>
    apiRequest('/api/leaves/adjustment', {
      method: 'POST',
      body: JSON.stringify(data),
    }),
  initialize: (employeeId: number) =>
    apiRequest(`/api/leaves/initialize/${employeeId}`, {
      method: 'POST',
    }),
};

// Flags API
export const flagApi = {
  submit: (date: string, reason: string) =>
    apiRequest<AttendanceFlag>('/api/flags', {
      method: 'POST',
      body: JSON.stringify({ date, reason }),
    }),
  getAll: (params?: { status?: string; employee_id?: number }) => {
    const q = new URLSearchParams();
    if (params?.status) q.append('status', params.status);
    if (params?.employee_id) q.append('employee_id', params.employee_id.toString());
    return apiRequest<unknown>(`/api/flags?${q.toString()}`).then((response) => toArray<AttendanceFlag>(response, ['flags', 'items']));
  },
  getCounts: () => apiRequest<{ open: number; under_review: number; resolved: number; total: number }>('/api/flags/counts'),
  getMyFlags: async () => toArray<AttendanceFlag>(await apiRequest<unknown>('/api/flags/my'), ['flags', 'items']),
  resolve: (id: number, status: FlagStatus, resolution_note?: string) =>
    apiRequest<AttendanceFlag>(`/api/flags/${id}`, {
      method: 'PUT',
      body: JSON.stringify({ status, resolution_note }),
    }),
};

// Export URLs (download directly via browser window / link with token)
export const getExportUrl = (type: 'attendance' | 'employees' | 'leaves' | 'flags', params?: Record<string, any>) => {
  const token = getStoredToken();
  const q = new URLSearchParams(params || {});
  if (token) q.append('token', token);
  const base = getApiBase();
  return `${base}/api/export/${type}?${q.toString()}`;
};

