export type AdminPage = 'dashboard' | 'employees' | 'agencies' | 'attendance' | 'leaves' | 'flags' | 'reports';
export type EmployeePage = 'calendar' | 'leaves' | 'flags' | 'notifications';

export type LastPage =
  | { role: 'ADMIN'; tab: AdminPage }
  | { role: 'EMPLOYEE'; tab: EmployeePage };

type StoredLastPage = LastPage & { savedAt: number };

const LAST_PAGE_KEY = 'worksy_last_page';
const ADMIN_PAGES: AdminPage[] = ['dashboard', 'employees', 'agencies', 'attendance', 'leaves', 'flags', 'reports'];
const EMPLOYEE_PAGES: EmployeePage[] = ['calendar', 'leaves', 'flags', 'notifications'];

type StorageLike = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;

const isLastPage = (value: unknown): value is LastPage => {
  if (!value || typeof value !== 'object') return false;
  const page = value as { role?: unknown; tab?: unknown };
  return page.role === 'ADMIN'
    ? ADMIN_PAGES.includes(page.tab as AdminPage)
    : page.role === 'EMPLOYEE' && EMPLOYEE_PAGES.includes(page.tab as EmployeePage);
};

export const saveLastPage = (
  page: LastPage,
  storage: StorageLike = localStorage,
  now = Date.now(),
): void => {
  if (!isLastPage(page)) return;
  const value: StoredLastPage = { ...page, savedAt: now };
  storage.setItem(LAST_PAGE_KEY, JSON.stringify(value));
};

export const getRecentLastPage = (
  storage: StorageLike = localStorage,
  now = Date.now(),
  maxAgeMs = 5000,
): LastPage | null => {
  const raw = storage.getItem(LAST_PAGE_KEY);
  if (!raw) return null;

  try {
    const value: unknown = JSON.parse(raw);
    if (
      !isLastPage(value)
      || !('savedAt' in value)
      || typeof value.savedAt !== 'number'
      || !Number.isFinite(value.savedAt)
    ) {
      storage.removeItem(LAST_PAGE_KEY);
      return null;
    }
    const age = now - value.savedAt;
    if (age < 0 || age > maxAgeMs) {
      storage.removeItem(LAST_PAGE_KEY);
      return null;
    }
    return { role: value.role, tab: value.tab } as LastPage;
  } catch {
    storage.removeItem(LAST_PAGE_KEY);
    return null;
  }
};

export const clearLastPage = (storage: StorageLike = localStorage): void => {
  storage.removeItem(LAST_PAGE_KEY);
};
