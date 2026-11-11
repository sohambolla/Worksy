import React, { useState, useEffect, useRef } from 'react';
import {
  ArrowRight,
  CalendarCheck,
  Users,
  Building2,
  CalendarDays,
  FileSpreadsheet,
  AlertTriangle,
  Bell,
  LayoutDashboard,
  LogOut,
  KeyRound,
  User as UserIcon,
  Menu,
  X,
  MoreHorizontal,
  Sun,
  Moon,
  Search,
  PanelLeftClose,
  PanelLeftOpen,
} from 'lucide-react';
import { ToastProvider, useToast } from './components/Toast';
import { ChangePasswordModal } from './components/ChangePasswordModal';
import { LoginView } from './views/auth/LoginView';
import { AdminDashboardView } from './views/admin/AdminDashboardView';
import { EmployeeManagementView } from './views/admin/EmployeeManagementView';
import { AgencyManagementView } from './views/admin/AgencyManagementView';
import { AttendanceManagementView } from './views/admin/AttendanceManagementView';
import { LeaveManagementView } from './views/admin/LeaveManagementView';
import { FlagManagementView } from './views/admin/FlagManagementView';
import { ExportReportsView } from './views/admin/ExportReportsView';
import { EmployeePortalView } from './views/employee/EmployeePortalView';
import {
  getStoredUser,
  getStoredToken,
  clearAuthSession,
  setStoredUser,
  authApi,
  flagApi,
  User,
} from './api/client';
import { clearLastPage, getRecentLastPage, saveLastPage, AdminPage, EmployeePage } from './utils/lastPage';

// Measure the restore window when this runtime starts. Login may take longer
// than five seconds, but that should not invalidate a prompt app reopen.
const APP_STARTED_AT = Date.now();
const THEME_STORAGE_KEY = 'worksy_theme';
type AppTheme = 'dark' | 'light';

export const AppContent: React.FC = () => {
  const [currentUser, setCurrentUser] = useState<User | null>(getStoredUser());
  const [adminTab, setAdminTab] = useState<AdminPage>('dashboard');
  const [employeeTab, setEmployeeTab] = useState<EmployeePage>('calendar');
  const [unreadFlagCount, setUnreadFlagCount] = useState(0);
  const [resolvedNotificationCount, setResolvedNotificationCount] = useState(0);
  const [showPasswordModal, setShowPasswordModal] = useState<boolean>(false);
  const [isVerifying, setIsVerifying] = useState<boolean>(true);
  const [isMobileMenuOpen, setIsMobileMenuOpen] = useState<boolean>(false);
  const [isSidebarCollapsed, setIsSidebarCollapsed] = useState(false);
  const [searchQuery, setSearchQuery] = useState('');
  const [isSearchOpen, setIsSearchOpen] = useState(false);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const [theme, setTheme] = useState<AppTheme>(() =>
    localStorage.getItem(THEME_STORAGE_KEY) === 'dark' ? 'dark' : 'light',
  );

  const { showToast } = useToast();

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    localStorage.setItem(THEME_STORAGE_KEY, theme);
  }, [theme]);

  useEffect(() => {
    const handleWorkspaceShortcut = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        setIsSearchOpen(true);
        window.setTimeout(() => searchInputRef.current?.focus(), 0);
      }
      if (event.key === 'Escape') setIsSearchOpen(false);
    };
    window.addEventListener('keydown', handleWorkspaceShortcut);
    return () => window.removeEventListener('keydown', handleWorkspaceShortcut);
  }, []);

  const toggleTheme = () => setTheme((current) => current === 'dark' ? 'light' : 'dark');

  useEffect(() => {
    const token = getStoredToken();
    if (token) {
      authApi
        .profile()
        .then((user) => {
          setCurrentUser(user);
          setStoredUser(user);
        })
        .catch(() => {
          clearAuthSession();
          setCurrentUser(null);
        })
        .finally(() => {
          setIsVerifying(false);
        });
    } else {
      setIsVerifying(false);
    }
  }, []);

  useEffect(() => {
    if (currentUser?.role !== 'ADMIN') {
      setUnreadFlagCount(0);
      return;
    }
    const seenStorageKey = `worksy_seen_flags_${currentUser.id}`;
    let seenFlagIds: number[] = [];
    try {
      const saved = JSON.parse(localStorage.getItem(seenStorageKey) || '[]');
      if (Array.isArray(saved)) seenFlagIds = saved.filter((id): id is number => Number.isInteger(id));
    } catch {
      seenFlagIds = [];
    }
    let active = true;
    const refreshFlagCount = async () => {
      try {
        const openFlags = await flagApi.getAll({ status: 'OPEN' });
        if (!active) return;
        const openIds = openFlags.map((flag) => Number(flag.id)).filter(Number.isSafeInteger);
        seenFlagIds = seenFlagIds.filter((id) => openIds.includes(id));
        if (adminTab === 'flags') {
          seenFlagIds = [...new Set([...seenFlagIds, ...openIds])];
        }
        try {
          localStorage.setItem(seenStorageKey, JSON.stringify(seenFlagIds));
        } catch {
          // The current visit can still clear the badge if local storage is unavailable.
        }
        const unseenCount = adminTab === 'flags'
          ? 0
          : openIds.filter((id) => !seenFlagIds.includes(id)).length;
        setUnreadFlagCount(Number.isFinite(unseenCount) ? unseenCount : 0);
      } catch {
        // Keep the last count visible if the dashboard API is temporarily unavailable.
      }
    };
    void refreshFlagCount();
    const interval = window.setInterval(refreshFlagCount, 30000);
    if (adminTab === 'flags') setUnreadFlagCount(0);
    return () => {
      active = false;
      window.clearInterval(interval);
    };
  }, [adminTab, currentUser?.id, currentUser?.role]);

  useEffect(() => {
    if (!currentUser) return;
    const saveCurrentPage = () => {
      if (currentUser.role === 'ADMIN') {
        saveLastPage({ role: 'ADMIN', tab: adminTab });
      } else {
        saveLastPage({ role: 'EMPLOYEE', tab: employeeTab });
      }
    };

    saveCurrentPage();
    const heartbeat = window.setInterval(() => {
      if (document.visibilityState === 'visible') saveCurrentPage();
    }, 1000);
    window.addEventListener('pagehide', saveCurrentPage);
    document.addEventListener('visibilitychange', saveCurrentPage);
    return () => {
      window.clearInterval(heartbeat);
      window.removeEventListener('pagehide', saveCurrentPage);
      document.removeEventListener('visibilitychange', saveCurrentPage);
    };
  }, [currentUser, adminTab, employeeTab]);

  const handleLoginSuccess = (user: User) => {
    const lastPage = getRecentLastPage(localStorage, APP_STARTED_AT);
    setAdminTab(lastPage?.role === 'ADMIN' && user.role === 'ADMIN' ? lastPage.tab : 'dashboard');
    setEmployeeTab(lastPage?.role === 'EMPLOYEE' && user.role === 'EMPLOYEE' ? lastPage.tab : 'calendar');
    clearLastPage();
    setCurrentUser(user);
  };

  const handleLogout = () => {
    clearAuthSession();
    clearLastPage();
    setAdminTab('dashboard');
    setEmployeeTab('calendar');
    setCurrentUser(null);
    setUnreadFlagCount(0);
    setResolvedNotificationCount(0);
    showToast('Signed out securely', 'info');
  };

  const handlePasswordChanged = () => {
    setShowPasswordModal(false);
    if (currentUser) {
      const updated = { ...currentUser, must_change_password: false };
      setCurrentUser(updated);
      setStoredUser(updated);
    }
  };

  if (isVerifying) {
    return (
      <div
        style={{
          minHeight: '100vh',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          color: 'var(--text-muted)',
          fontSize: '0.9375rem',
        }}
      >
        Initializing Worksy...
      </div>
    );
  }

  // If not logged in, show Login
  if (!currentUser) {
    return (
      <div className="login-theme-shell">
        <LoginView onLoginSuccess={handleLoginSuccess} />
      </div>
    );
  }

  // If user is forced to change password on first login
  if (currentUser.must_change_password) {
    return (
      <div style={{ minHeight: '100vh' }}>
        <ChangePasswordModal isForced={true} onSuccess={handlePasswordChanged} />
      </div>
    );
  }

  const pageTitle = currentUser.role === 'ADMIN'
    ? ({
        dashboard: 'Dashboard',
        employees: 'Employees',
        agencies: 'Agencies & Rules',
        attendance: 'Attendance',
        leaves: 'Leave Engine',
        flags: 'Flags',
        reports: 'Reports & Export',
      } satisfies Record<AdminPage, string>)[adminTab]
    : ({ calendar: 'My Attendance', leaves: 'My Leave', flags: 'My Requests', notifications: 'Notifications' } satisfies Record<EmployeePage, string>)[employeeTab];
  const visibleFlagCount = adminTab === 'flags' ? 0 : unreadFlagCount;
  const searchItems = currentUser.role === 'ADMIN'
    ? [
        { label: 'Dashboard', detail: 'Workforce overview and daily activity', page: 'dashboard' as AdminPage, icon: LayoutDashboard },
        { label: 'Employees', detail: 'Directory and employee profiles', page: 'employees' as AdminPage, icon: Users },
        { label: 'Attendance', detail: 'Daily records and monthly calendars', page: 'attendance' as AdminPage, icon: CalendarCheck },
        { label: 'Leaves', detail: 'Balances, adjustments, and leave policy', page: 'leaves' as AdminPage, icon: CalendarDays },
        { label: 'Agencies & Rules', detail: 'Agency profiles and leave rules', page: 'agencies' as AdminPage, icon: Building2 },
        { label: 'Flags', detail: 'Review attendance requests', page: 'flags' as AdminPage, icon: AlertTriangle },
        { label: 'Reports & Export', detail: 'Download attendance and workforce reports', page: 'reports' as AdminPage, icon: FileSpreadsheet },
      ]
    : [
        { label: 'My Attendance', detail: 'Your monthly attendance calendar', page: 'calendar' as EmployeePage, icon: CalendarDays },
        { label: 'My Leave', detail: 'Your leave balance and history', page: 'leaves' as EmployeePage, icon: CalendarCheck },
        { label: 'Requests', detail: 'Report an attendance discrepancy', page: 'flags' as EmployeePage, icon: AlertTriangle },
        { label: 'Notifications', detail: 'Updates about resolved requests', page: 'notifications' as EmployeePage, icon: Bell },
      ];
  const filteredSearchItems = searchItems.filter((item) =>
    `${item.label} ${item.detail}`.toLowerCase().includes(searchQuery.trim().toLowerCase()),
  ).slice(0, 5);
  const openSearchPage = (page: AdminPage | EmployeePage) => {
    if (currentUser.role === 'ADMIN') setAdminTab(page as AdminPage);
    else setEmployeeTab(page as EmployeePage);
    setSearchQuery('');
    setIsSearchOpen(false);
    searchInputRef.current?.blur();
  };
  const notificationCount = currentUser.role === 'ADMIN' ? unreadFlagCount : resolvedNotificationCount;
  const activePageKey = currentUser.role === 'ADMIN' ? adminTab : employeeTab;
  const moduleClass = `module-${currentUser.role.toLowerCase()}-${activePageKey}`;
  const currentDateLabel = new Intl.DateTimeFormat('en-IN', {
    weekday: 'short', month: 'short', day: 'numeric',
  }).format(new Date());

  return (
    <div className={`app-shell${isSidebarCollapsed ? ' sidebar-collapsed' : ''}`}>
      <aside className="desktop-sidebar" aria-label="Main navigation">
        <div className="sidebar-brand">
          <div className="brand-mark"><CalendarCheck size={21} color="#fff" /></div>
          <div className="sidebar-brand-copy"><strong>Worksy</strong><span>WORKFORCE OPERATIONS</span></div>
          {!isSidebarCollapsed && (
            <button
              type="button"
              className="sidebar-collapse-button"
              onClick={() => setIsSidebarCollapsed(true)}
              aria-label="Collapse sidebar"
              title="Collapse sidebar"
            >
              <PanelLeftClose size={16} />
            </button>
          )}
        </div>

        <div className="sidebar-section-label">Workspace</div>
        <nav className="sidebar-nav">
          {currentUser.role === 'ADMIN' ? (
            <>
              <button title="Dashboard" aria-current={adminTab === 'dashboard' ? 'page' : undefined} className={adminTab === 'dashboard' ? 'active' : ''} onClick={() => setAdminTab('dashboard')}><LayoutDashboard size={18} /><span>Dashboard</span></button>
              <button title="Employees" aria-current={adminTab === 'employees' ? 'page' : undefined} className={adminTab === 'employees' ? 'active' : ''} onClick={() => setAdminTab('employees')}><Users size={18} /><span>Employees</span></button>
              <button title="Attendance" aria-current={adminTab === 'attendance' ? 'page' : undefined} className={adminTab === 'attendance' ? 'active' : ''} onClick={() => setAdminTab('attendance')}><CalendarCheck size={18} /><span>Attendance</span></button>
              <button title="Leaves" aria-current={adminTab === 'leaves' ? 'page' : undefined} className={adminTab === 'leaves' ? 'active' : ''} onClick={() => setAdminTab('leaves')}><CalendarDays size={18} /><span>Leaves</span></button>
              <button title="Agencies & Rules" aria-current={adminTab === 'agencies' ? 'page' : undefined} className={adminTab === 'agencies' ? 'active' : ''} onClick={() => setAdminTab('agencies')}><Building2 size={18} /><span>Agencies & Rules</span></button>
              <button title="Flags" aria-current={adminTab === 'flags' ? 'page' : undefined} className={adminTab === 'flags' ? 'active' : ''} onClick={() => setAdminTab('flags')}><AlertTriangle size={18} /><span>Flags</span><span className={`nav-count${visibleFlagCount === 0 ? ' is-zero' : ''}`}>{visibleFlagCount > 99 ? '99+' : visibleFlagCount}</span></button>
              <button title="Reports & Export" aria-current={adminTab === 'reports' ? 'page' : undefined} className={adminTab === 'reports' ? 'active' : ''} onClick={() => setAdminTab('reports')}><FileSpreadsheet size={18} /><span>Reports & Export</span></button>
            </>
          ) : (
            <>
              <button title="My Attendance" aria-current={employeeTab === 'calendar' ? 'page' : undefined} className={employeeTab === 'calendar' ? 'active' : ''} onClick={() => setEmployeeTab('calendar')}><CalendarDays size={18} /><span>My Attendance</span></button>
              <button title="My Leave" aria-current={employeeTab === 'leaves' ? 'page' : undefined} className={employeeTab === 'leaves' ? 'active' : ''} onClick={() => setEmployeeTab('leaves')}><CalendarCheck size={18} /><span>My Leave</span></button>
              <button title="Requests" aria-current={employeeTab === 'flags' ? 'page' : undefined} className={employeeTab === 'flags' ? 'active' : ''} onClick={() => setEmployeeTab('flags')}><AlertTriangle size={18} /><span>Requests</span></button>
              <button title="Notifications" aria-current={employeeTab === 'notifications' ? 'page' : undefined} className={employeeTab === 'notifications' ? 'active' : ''} onClick={() => setEmployeeTab('notifications')}><Bell size={18} /><span>Notifications</span>{resolvedNotificationCount > 0 && <span className="nav-count">{resolvedNotificationCount > 99 ? '99+' : resolvedNotificationCount}</span>}</button>
            </>
          )}
        </nav>

        <div className="sidebar-footer">
          <button className="sidebar-action" onClick={toggleTheme} aria-label={`Switch to ${theme === 'dark' ? 'light' : 'dark'} mode`}>
            {theme === 'dark' ? <Sun size={17} /> : <Moon size={17} />}
            <span>{theme === 'dark' ? 'Light mode' : 'Dark mode'}</span>
            <span className="theme-state">{theme === 'dark' ? 'Dark' : 'Light'}</span>
          </button>
          <button className="sidebar-action" onClick={() => setShowPasswordModal(true)}><KeyRound size={17} /><span>Change password</span></button>
          <div className="sidebar-user">
            <span className="sidebar-avatar"><UserIcon size={17} /></span>
            <span className="sidebar-user-copy"><strong>{currentUser.username}</strong><small>{currentUser.role === 'ADMIN' ? 'Administrator' : 'Employee'}</small></span>
            <button onClick={handleLogout} className="sidebar-signout" aria-label="Sign out" title="Sign out"><LogOut size={17} /></button>
          </div>
        </div>
      </aside>

      {isSidebarCollapsed && (
        <button
          type="button"
          className="sidebar-collapse-button sidebar-collapse-button--intersection"
          onClick={() => setIsSidebarCollapsed(false)}
          aria-label="Expand sidebar"
          title="Expand sidebar"
        >
          <PanelLeftOpen size={16} />
        </button>
      )}

      <div className="app-content">
      {/* Top Main Navigation Bar */}
      <header
        className="app-topbar"
        style={{
          position: 'sticky',
          top: 0,
          zIndex: 100,
          background: 'var(--topbar-bg)',
          backdropFilter: 'blur(16px)',
          WebkitBackdropFilter: 'blur(16px)',
          borderBottom: '1px solid var(--border-subtle)',
        }}
      >
        <div
          style={{
            maxWidth: '1440px',
            margin: '0 auto',
            padding: '0.75rem 1.5rem',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: '1rem',
          }}
        >
          {/* Logo & Brand */}
          <div style={{ display: 'flex', alignItems: 'center', gap: '0.875rem' }}>
            <div
              style={{
                width: '38px',
                height: '38px',
                borderRadius: '10px',
                background: 'var(--gradient-brand)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                boxShadow: '0 4px 14px rgba(99, 102, 241, 0.4)',
              }}
            >
              <CalendarCheck size={22} color="#ffffff" />
            </div>
            <div>
              <span
                style={{
                  fontFamily: 'var(--font-display)',
                  fontSize: '1.25rem',
                  fontWeight: 800,
                  letterSpacing: '-0.02em',
                }}
              >
                Worksy
              </span>
            </div>
          </div>

          <div className="topbar-page-title">
            <span>WORKSPACE / {currentUser.role === 'ADMIN' ? 'ADMINISTRATION' : 'MY ACCOUNT'}</span>
            <strong>{pageTitle}</strong>
          </div>

          <div
            className="global-search"
            onBlur={(event) => {
              if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setIsSearchOpen(false);
            }}
          >
            <Search size={17} aria-hidden="true" />
            <input
              ref={searchInputRef}
              type="search"
              role="combobox"
              aria-label="Search Worksy pages"
              aria-expanded={isSearchOpen}
              aria-controls="workspace-search-results"
              placeholder="Search workspace"
              value={searchQuery}
              onFocus={() => setIsSearchOpen(true)}
              onChange={(event) => { setSearchQuery(event.target.value); setIsSearchOpen(true); }}
              onKeyDown={(event) => {
                if (event.key === 'Escape') {
                  setIsSearchOpen(false);
                  searchInputRef.current?.blur();
                }
                if (event.key === 'Enter' && filteredSearchItems.length) {
                  event.preventDefault();
                  openSearchPage(filteredSearchItems[0].page);
                }
              }}
            />
            <kbd>Ctrl K</kbd>
            {isSearchOpen && (
              <div className="global-search-results" id="workspace-search-results" role="listbox">
                <span className="search-results-label">WORKSPACE PAGES</span>
                {filteredSearchItems.length ? filteredSearchItems.map((item) => {
                  const ItemIcon = item.icon;
                  return (
                    <button
                      type="button"
                      role="option"
                      aria-selected="false"
                      key={item.label}
                      onMouseDown={(event) => event.preventDefault()}
                      onClick={() => openSearchPage(item.page)}
                    >
                      <span className="search-result-icon"><ItemIcon size={16} /></span>
                      <span><strong>{item.label}</strong><small>{item.detail}</small></span>
                      <ArrowRight size={15} />
                    </button>
                  );
                }) : <p className="search-empty-state">No workspace pages match “{searchQuery}”.</p>}
                <span className="search-results-hint">Navigate with Enter · close with Esc</span>
              </div>
            )}
          </div>

          <div className="topbar-utilities">
            <span className="topbar-date"><CalendarDays size={15} />{currentDateLabel}</span>
            <button
              type="button"
              className="topbar-icon-button topbar-notifications"
              aria-label={`${notificationCount} ${currentUser.role === 'ADMIN' ? 'unread flags' : 'unread notifications'}`}
              title={currentUser.role === 'ADMIN' ? 'Open attendance flags' : 'Open notifications'}
              onClick={() => currentUser.role === 'ADMIN' ? setAdminTab('flags') : setEmployeeTab('notifications')}
            >
              <Bell size={18} />
              {notificationCount > 0 && <span className="topbar-notification-count">{notificationCount > 99 ? '99+' : notificationCount}</span>}
            </button>
            <button
              onClick={toggleTheme}
              className="topbar-icon-button topbar-theme-button"
              title={`Switch to ${theme === 'dark' ? 'light' : 'dark'} mode`}
              aria-label={`Switch to ${theme === 'dark' ? 'light' : 'dark'} mode`}
            >
              {theme === 'dark' ? <Sun size={17} /> : <Moon size={17} />}
            </button>
            <div className="topbar-profile">
              <span className="topbar-profile-avatar"><UserIcon size={16} /></span>
              <span><strong>{currentUser.username}</strong><small>{currentUser.role === 'ADMIN' ? 'Administrator' : 'Employee'}</small></span>
            </div>
          </div>

          {/* Admin Navigation Pills (Desktop Only) */}
          {currentUser.role === 'ADMIN' && (
            <nav
              className="desktop-nav"
              style={{
                alignItems: 'center',
                gap: '0.25rem',
                padding: '0.25rem',
                background: 'rgba(255, 255, 255, 0.03)',
                borderRadius: 'var(--radius-lg)',
                border: '1px solid var(--border-subtle)',
              }}
            >
              <button
                onClick={() => setAdminTab('dashboard')}
                className={`btn btn-sm ${adminTab === 'dashboard' ? 'btn-primary' : 'btn-ghost'}`}
              >
                <LayoutDashboard size={14} /> Overview
              </button>
              <button
                onClick={() => setAdminTab('employees')}
                className={`btn btn-sm ${adminTab === 'employees' ? 'btn-primary' : 'btn-ghost'}`}
              >
                <Users size={14} /> Employees
              </button>
              <button
                onClick={() => setAdminTab('agencies')}
                className={`btn btn-sm ${adminTab === 'agencies' ? 'btn-primary' : 'btn-ghost'}`}
              >
                <Building2 size={14} /> Agencies & Rules
              </button>
              <button
                onClick={() => setAdminTab('attendance')}
                className={`btn btn-sm ${adminTab === 'attendance' ? 'btn-primary' : 'btn-ghost'}`}
              >
                <CalendarCheck size={14} /> Attendance
              </button>
              <button
                onClick={() => setAdminTab('leaves')}
                className={`btn btn-sm ${adminTab === 'leaves' ? 'btn-primary' : 'btn-ghost'}`}
              >
                <CalendarDays size={14} /> Leave Engine
              </button>
              <button
                onClick={() => setAdminTab('flags')}
                className={`btn btn-sm ${adminTab === 'flags' ? 'btn-primary' : 'btn-ghost'}`}
              >
                <AlertTriangle size={14} /> Flags ({visibleFlagCount})
              </button>
              <button
                onClick={() => setAdminTab('reports')}
                className={`btn btn-sm ${adminTab === 'reports' ? 'btn-primary' : 'btn-ghost'}`}
              >
                <FileSpreadsheet size={14} /> Export
              </button>
            </nav>
          )}

          <div className="topbar-mobile-actions">
            <button
              onClick={() => setIsMobileMenuOpen(!isMobileMenuOpen)}
              className="btn btn-ghost btn-sm mobile-only"
              style={{
                padding: '0.45rem',
                borderRadius: 'var(--radius-md)',
                color: isMobileMenuOpen ? 'var(--accent-primary)' : 'var(--text-main)',
                border: '1px solid var(--border-subtle)',
              }}
              title="Toggle Menu"
            >
              {isMobileMenuOpen ? <X size={20} /> : <Menu size={20} />}
            </button>
          </div>
        </div>
      </header>

      {/* Mobile Drawer (When Open) */}
      {isMobileMenuOpen && (
        <div className="mobile-drawer">
          <div style={{ display: 'flex', flexDirection: 'column', gap: '0.5rem' }}>
            <div style={{ padding: '0.5rem', color: 'var(--text-muted)', fontSize: '0.75rem', textTransform: 'uppercase', letterSpacing: '0.05em' }}>
              Navigation Menu
            </div>

            {currentUser.role === 'ADMIN' ? (
              <>
                <button
                  onClick={() => { setAdminTab('dashboard'); setIsMobileMenuOpen(false); }}
                  className={`btn ${adminTab === 'dashboard' ? 'btn-primary' : 'btn-ghost'}`}
                  style={{ justifyContent: 'flex-start', padding: '0.75rem 1rem', width: '100%', fontSize: '0.9375rem' }}
                >
                  <LayoutDashboard size={18} /> Overview Dashboard
                </button>
                <button
                  onClick={() => { setAdminTab('employees'); setIsMobileMenuOpen(false); }}
                  className={`btn ${adminTab === 'employees' ? 'btn-primary' : 'btn-ghost'}`}
                  style={{ justifyContent: 'flex-start', padding: '0.75rem 1rem', width: '100%', fontSize: '0.9375rem' }}
                >
                  <Users size={18} /> Employee Directory
                </button>
                <button
                  onClick={() => { setAdminTab('agencies'); setIsMobileMenuOpen(false); }}
                  className={`btn ${adminTab === 'agencies' ? 'btn-primary' : 'btn-ghost'}`}
                  style={{ justifyContent: 'flex-start', padding: '0.75rem 1rem', width: '100%', fontSize: '0.9375rem' }}
                >
                  <Building2 size={18} /> Agencies & Policies
                </button>
                <button
                  onClick={() => { setAdminTab('attendance'); setIsMobileMenuOpen(false); }}
                  className={`btn ${adminTab === 'attendance' ? 'btn-primary' : 'btn-ghost'}`}
                  style={{ justifyContent: 'flex-start', padding: '0.75rem 1rem', width: '100%', fontSize: '0.9375rem' }}
                >
                  <CalendarCheck size={18} /> Attendance Records
                </button>
                <button
                  onClick={() => { setAdminTab('leaves'); setIsMobileMenuOpen(false); }}
                  className={`btn ${adminTab === 'leaves' ? 'btn-primary' : 'btn-ghost'}`}
                  style={{ justifyContent: 'flex-start', padding: '0.75rem 1rem', width: '100%', fontSize: '0.9375rem' }}
                >
                  <CalendarDays size={18} /> Leave Balances & Adjustments
                </button>
                <button
                  onClick={() => { setAdminTab('flags'); setIsMobileMenuOpen(false); }}
                  className={`btn ${adminTab === 'flags' ? 'btn-primary' : 'btn-ghost'}`}
                  style={{ justifyContent: 'flex-start', padding: '0.75rem 1rem', width: '100%', fontSize: '0.9375rem' }}
                >
                  <AlertTriangle size={18} /> Flagged Regularizations ({visibleFlagCount})
                </button>
                <button
                  onClick={() => { setAdminTab('reports'); setIsMobileMenuOpen(false); }}
                  className={`btn ${adminTab === 'reports' ? 'btn-primary' : 'btn-ghost'}`}
                  style={{ justifyContent: 'flex-start', padding: '0.75rem 1rem', width: '100%', fontSize: '0.9375rem' }}
                >
                  <FileSpreadsheet size={18} /> Export Reports (Excel)
                </button>
              </>
            ) : (
              <>
                <button
                  onClick={() => { setEmployeeTab('calendar'); setIsMobileMenuOpen(false); }}
                  className={`btn ${employeeTab === 'calendar' ? 'btn-primary' : 'btn-ghost'}`}
                  style={{ justifyContent: 'flex-start', padding: '0.75rem 1rem', width: '100%', fontSize: '0.9375rem' }}
                ><CalendarDays size={18} /> My Attendance</button>
                <button
                  onClick={() => { setEmployeeTab('leaves'); setIsMobileMenuOpen(false); }}
                  className={`btn ${employeeTab === 'leaves' ? 'btn-primary' : 'btn-ghost'}`}
                  style={{ justifyContent: 'flex-start', padding: '0.75rem 1rem', width: '100%', fontSize: '0.9375rem' }}
                ><CalendarCheck size={18} /> My Leave</button>
                <button
                  onClick={() => { setEmployeeTab('flags'); setIsMobileMenuOpen(false); }}
                  className={`btn ${employeeTab === 'flags' ? 'btn-primary' : 'btn-ghost'}`}
                  style={{ justifyContent: 'flex-start', padding: '0.75rem 1rem', width: '100%', fontSize: '0.9375rem' }}
                ><AlertTriangle size={18} /> Requests</button>
                <button
                  onClick={() => { setEmployeeTab('notifications'); setIsMobileMenuOpen(false); }}
                  className={`btn ${employeeTab === 'notifications' ? 'btn-primary' : 'btn-ghost'}`}
                  style={{ justifyContent: 'flex-start', padding: '0.75rem 1rem', width: '100%', fontSize: '0.9375rem' }}
                ><Bell size={18} /> Notifications{resolvedNotificationCount > 0 ? ` (${resolvedNotificationCount})` : ''}</button>
              </>
            )}

            <div style={{ height: '1px', background: 'var(--border-subtle)', margin: '0.75rem 0' }} />

            <div style={{ padding: '0.5rem', color: 'var(--text-muted)', fontSize: '0.75rem', textTransform: 'uppercase', letterSpacing: '0.05em' }}>
              Account Settings
            </div>

            <button
              onClick={() => { setShowPasswordModal(true); setIsMobileMenuOpen(false); }}
              className="btn btn-ghost"
              style={{ justifyContent: 'flex-start', padding: '0.75rem 1rem', width: '100%' }}
            >
              <KeyRound size={18} /> Change Password
            </button>

            <button
              onClick={() => { handleLogout(); setIsMobileMenuOpen(false); }}
              className="btn btn-secondary"
              style={{ justifyContent: 'flex-start', padding: '0.75rem 1rem', width: '100%', marginTop: '0.25rem' }}
            >
              <LogOut size={18} /> Sign Out
            </button>
          </div>
        </div>
      )}

      {/* Mobile Bottom Navigation Bar (Admin Quick Access) */}
      {currentUser.role === 'ADMIN' && (
        <nav className="mobile-bottom-nav">
          <button
            onClick={() => { setAdminTab('dashboard'); setIsMobileMenuOpen(false); }}
            className={`mobile-bottom-tab ${adminTab === 'dashboard' && !isMobileMenuOpen ? 'active' : ''}`}
          >
            <LayoutDashboard size={19} />
            <span>Overview</span>
          </button>
          <button
            onClick={() => { setAdminTab('employees'); setIsMobileMenuOpen(false); }}
            className={`mobile-bottom-tab ${adminTab === 'employees' && !isMobileMenuOpen ? 'active' : ''}`}
          >
            <Users size={19} />
            <span>Employees</span>
          </button>
          <button
            onClick={() => { setAdminTab('attendance'); setIsMobileMenuOpen(false); }}
            className={`mobile-bottom-tab ${adminTab === 'attendance' && !isMobileMenuOpen ? 'active' : ''}`}
          >
            <CalendarCheck size={19} />
            <span>Attendance</span>
          </button>
          <button
            onClick={() => { setAdminTab('leaves'); setIsMobileMenuOpen(false); }}
            className={`mobile-bottom-tab ${adminTab === 'leaves' && !isMobileMenuOpen ? 'active' : ''}`}
          >
            <CalendarDays size={19} />
            <span>Leaves</span>
          </button>
          <button
            onClick={() => setIsMobileMenuOpen(!isMobileMenuOpen)}
            className={`mobile-bottom-tab ${isMobileMenuOpen ? 'active' : ''}`}
          >
            {isMobileMenuOpen ? <X size={19} /> : <MoreHorizontal size={19} />}
            <span>{isMobileMenuOpen ? 'Close' : 'More'}</span>
          </button>
        </nav>
      )}

      {/* Main Page Body Container */}
      <main className="app-main-content">
        <div key={moduleClass} className={`page-transition module-frame ${moduleClass}`}>
          {currentUser.role === 'ADMIN' ? (
            <>
              {adminTab === 'dashboard' && <AdminDashboardView onNavigate={(tab) => setAdminTab(tab)} />}
              {adminTab === 'employees' && <EmployeeManagementView />}
              {adminTab === 'agencies' && <AgencyManagementView />}
              {adminTab === 'attendance' && <AttendanceManagementView />}
              {adminTab === 'leaves' && <LeaveManagementView />}
              {adminTab === 'flags' && <FlagManagementView />}
              {adminTab === 'reports' && <ExportReportsView />}
            </>
          ) : (
            <EmployeePortalView
              user={currentUser}
              initialTab={employeeTab}
              onTabChange={setEmployeeTab}
              onResolvedNotificationCount={setResolvedNotificationCount}
            />
          )}
        </div>
      </main>

      {/* Change Password Modal (Triggered on demand) */}
      {showPasswordModal && (
        <ChangePasswordModal
          isForced={false}
          onSuccess={handlePasswordChanged}
          onCancel={() => setShowPasswordModal(false)}
        />
      )}
      </div>
    </div>
  );
};

export default function App() {
  return (
    <ToastProvider>
      <AppContent />
    </ToastProvider>
  );
}
