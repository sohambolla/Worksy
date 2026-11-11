import React, { useState } from 'react';
import { ModalPortal } from '../../components/ModalPortal';
import {
  ArrowLeft,
  ArrowRight,
  CalendarCheck,
  CheckCircle2,
  Eye,
  EyeOff,
  Globe,
  LockKeyhole,
  RotateCcw,
  Settings2,
  ShieldCheck,
  UserRound,
  X,
} from 'lucide-react';
import {
  authApi,
  setAuthSession,
  User as UserType,
  getStoredServerUrl,
  setStoredServerUrl,
  DEFAULT_SERVER_URL,
} from '../../api/client';
import { useToast } from '../../components/Toast';
import { GlareButton } from '../../components/GlareButton';

interface LoginViewProps {
  onLoginSuccess: (user: UserType) => void;
}

type LoginRole = UserType['role'];

const REMEMBERED_USERNAME_KEY = 'worksy_remembered_username';

const readRememberedUsername = () => {
  try {
    return localStorage.getItem(REMEMBERED_USERNAME_KEY) || '';
  } catch {
    return '';
  }
};

export const LoginView: React.FC<LoginViewProps> = ({ onLoginSuccess }) => {
  const [selectedRole, setSelectedRole] = useState<LoginRole | null>(null);
  const [username, setUsername] = useState(readRememberedUsername);
  const [password, setPassword] = useState('');
  const [rememberUsername, setRememberUsername] = useState(() => Boolean(readRememberedUsername()));
  const [showPassword, setShowPassword] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [showServerModal, setShowServerModal] = useState(false);
  const [serverUrl, setServerUrl] = useState(getStoredServerUrl());
  const [testingServer, setTestingServer] = useState(false);
  const [testResult, setTestResult] = useState<{ ok: boolean; msg: string } | null>(null);

  const { showToast } = useToast();

  const handleTestConnection = async () => {
    setTestingServer(true);
    setTestResult(null);
    try {
      const clean = (serverUrl || '').trim().replace(/\/+$/, '');
      if (!clean) throw new Error('Enter the Worksy server URL first.');
      const response = await fetch(`${clean}/api/health`, { method: 'GET' });
      if (!response.ok) throw new Error(`The server returned HTTP ${response.status}.`);
      setTestResult({ ok: true, msg: 'Worksy server reached successfully.' });
      showToast('Server connected.', 'success');
    } catch (cause) {
      setTestResult({
        ok: false,
        msg: cause instanceof Error ? cause.message : 'Cannot connect to this server address.',
      });
    } finally {
      setTestingServer(false);
    }
  };

  const handleSaveServerUrl = () => {
    const clean = (serverUrl || '').trim().replace(/\/+$/, '');
    setStoredServerUrl(clean);
    showToast('Server URL saved.', 'success');
    setShowServerModal(false);
  };

  const handleResetServerUrl = () => {
    setServerUrl(DEFAULT_SERVER_URL);
    setStoredServerUrl(DEFAULT_SERVER_URL);
    setTestResult(null);
    showToast('Reset to the local Worksy server URL.', 'info');
  };

  const handleLogin = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!selectedRole) return;

    setError(null);
    setLoading(true);
    try {
      const response = await authApi.login(username.trim(), password);
      const user: UserType = {
        ...response.user,
        must_change_password: response.must_change_password ?? response.user.must_change_password ?? false,
      };

      // The selected card only chooses a login path. The API's persisted role remains authoritative.
      if (user.role !== selectedRole) {
        setPassword('');
        setError(`This account is registered for ${user.role === 'ADMIN' ? 'Admin' : 'Employee'} access. Choose that sign-in option to continue.`);
        return;
      }

      try {
        if (rememberUsername) localStorage.setItem(REMEMBERED_USERNAME_KEY, username.trim());
        else localStorage.removeItem(REMEMBERED_USERNAME_KEY);
      } catch {
        // Signing in still works when browser storage is disabled.
      }

      setAuthSession(response.access_token, user);
      showToast(`Welcome back, ${user.username}.`, 'success');
      onLoginSuccess(user);
    } catch (cause) {
      const message = cause instanceof Error ? cause.message : '';
      if (message.includes('Failed to fetch') || message.includes('NetworkError') || message.includes('Load failed')) {
        setError('Worksy could not reach the server. Check your connection or open Server settings.');
      } else {
        setError(message || 'The username or password is incorrect.');
      }
    } finally {
      setLoading(false);
    }
  };

  const updateCardTilt = (event: React.PointerEvent<HTMLButtonElement>) => {
    if (event.pointerType !== 'mouse') return;
    const bounds = event.currentTarget.getBoundingClientRect();
    const x = (event.clientX - bounds.left) / bounds.width - 0.5;
    const y = (event.clientY - bounds.top) / bounds.height - 0.5;
    event.currentTarget.style.setProperty('--tilt-x', `${(-y * 4).toFixed(2)}deg`);
    event.currentTarget.style.setProperty('--tilt-y', `${(x * 5).toFixed(2)}deg`);
  };

  const resetCardTilt = (event: React.PointerEvent<HTMLButtonElement>) => {
    event.currentTarget.style.setProperty('--tilt-x', '0deg');
    event.currentTarget.style.setProperty('--tilt-y', '0deg');
  };

  return (
    <div className="login-page">
      <div className="login-atmosphere" aria-hidden="true">
        <span className="login-orb login-orb-one" />
        <span className="login-orb login-orb-two" />
        <span className="login-orbit login-orbit-one" />
        <span className="login-orbit login-orbit-two" />
      </div>

      <main className="login-layout">
        <header className="login-brand">
          <span className="login-brand-mark"><CalendarCheck size={24} strokeWidth={2.2} /></span>
          <span className="login-brand-copy">
            <span className="login-brand-eyebrow">WORKFORCE OPERATIONS</span>
            <strong>Worksy</strong>
          </span>
          <span className="login-secure-status"><span /> Secure access</span>
        </header>

        {!selectedRole ? (
          <section className="login-landing" aria-labelledby="login-title">
            <div className="login-intro">
              <span className="login-eyebrow">ATTENDANCE · PEOPLE · OPERATIONS</span>
              <h1 id="login-title">Workforce, in better focus.</h1>
              <p>Sign in to manage attendance, employee records, and agency operations in one place.</p>
            </div>

            <div className="login-role-grid">
              <button
                type="button"
                className="login-role-card login-role-admin"
                onClick={() => { setSelectedRole('ADMIN'); setError(null); }}
                onPointerMove={updateCardTilt}
                onPointerLeave={resetCardTilt}
                aria-label="Continue to Admin sign in"
              >
                <span className="role-card-topline"><span className="role-card-index">01</span><span className="role-card-status"><span /> ADMIN ACCESS</span></span>
                <span className="role-icon-stage"><span className="role-icon-backplate" /><ShieldCheck size={31} strokeWidth={1.8} /></span>
                <span className="role-card-title">Admin Login</span>
                <span className="role-card-description">Manage your workforce, attendance, agencies, and reporting.</span>
                <span className="role-card-cta">Continue as Admin <ArrowRight size={17} /></span>
              </button>

              <button
                type="button"
                className="login-role-card login-role-employee"
                onClick={() => { setSelectedRole('EMPLOYEE'); setError(null); }}
                onPointerMove={updateCardTilt}
                onPointerLeave={resetCardTilt}
                aria-label="Continue to Employee sign in"
              >
                <span className="role-card-topline"><span className="role-card-index">02</span><span className="role-card-status"><span /> EMPLOYEE ACCESS</span></span>
                <span className="role-icon-stage"><span className="role-icon-backplate" /><UserRound size={30} strokeWidth={1.8} /></span>
                <span className="role-card-title">Employee Login</span>
                <span className="role-card-description">View your attendance, leave balance, and workplace updates.</span>
                <span className="role-card-cta">Continue as Employee <ArrowRight size={17} /></span>
              </button>
            </div>

            <p className="login-role-note"><LockKeyhole size={14} /> Your access is determined by your Worksy account.</p>
          </section>
        ) : (
          <section className="login-auth-stage" aria-labelledby="login-form-title">
            <button
              type="button"
              className="login-back-button"
              onClick={() => { setSelectedRole(null); setError(null); setPassword(''); }}
            >
              <ArrowLeft size={16} /> Choose another sign-in
            </button>

            <article className={`login-form-card login-form-${selectedRole.toLowerCase()}`}>
              <div className="login-form-brand-mark"><CalendarCheck size={23} /></div>
              <span className="login-form-kicker">{selectedRole === 'ADMIN' ? 'WORKSPACE ADMINISTRATION' : 'YOUR WORKSY ACCOUNT'}</span>
              <h1 id="login-form-title">{selectedRole === 'ADMIN' ? 'Welcome back' : 'Good to see you'}</h1>
              <p className="login-form-subtitle">
                {selectedRole === 'ADMIN'
                  ? 'Sign in with your administrator account to continue.'
                  : 'Sign in with the username provided by your administrator.'}
              </p>

              {error && <div className="login-error" role="alert">{error}</div>}

              <form onSubmit={handleLogin} className="login-form-fields">
                <div className="login-field">
                  <label htmlFor="worksy-username">Username</label>
                  <div className="login-input-wrap">
                    <UserRound size={17} aria-hidden="true" />
                    <input
                      id="worksy-username"
                      type="text"
                      className="form-control login-credential-input"
                      autoComplete="username"
                      autoFocus
                      value={username}
                      onChange={(event) => setUsername(event.target.value)}
                      placeholder="Enter your Worksy username"
                      required
                    />
                  </div>
                </div>

                <div className="login-field">
                  <label htmlFor="worksy-password">Password</label>
                  <div className="login-input-wrap">
                    <LockKeyhole size={17} aria-hidden="true" />
                    <input
                      id="worksy-password"
                      type={showPassword ? 'text' : 'password'}
                      className="form-control login-credential-input"
                      autoComplete="current-password"
                      value={password}
                      onChange={(event) => setPassword(event.target.value)}
                      placeholder="Enter your password"
                      required
                    />
                    <button
                      type="button"
                      className="login-password-toggle"
                      onClick={() => setShowPassword((visible) => !visible)}
                      aria-label={showPassword ? 'Hide password' : 'Show password'}
                      aria-pressed={showPassword}
                    >
                      {showPassword ? <EyeOff size={17} /> : <Eye size={17} />}
                    </button>
                  </div>
                </div>

                <div className="login-form-options">
                  <label className="login-remember-option">
                    <input type="checkbox" checked={rememberUsername} onChange={(event) => setRememberUsername(event.target.checked)} />
                    <span>Remember username</span>
                  </label>
                  <button
                    type="button"
                    className="login-help-link"
                    onClick={() => showToast('Contact your Worksy administrator to reset your password.', 'info')}
                  >
                    Forgot password?
                  </button>
                </div>

                <GlareButton type="submit" className="login-submit-button" disabled={loading}>
                  {loading ? <><span className="login-spinner" /> Signing in…</> : <>Sign in securely <ArrowRight size={17} /></>}
                </GlareButton>
              </form>

              <div className="login-form-divider"><span /> <span>Protected Worksy access</span> <span /></div>
              <p className="login-form-security"><ShieldCheck size={15} /> Role access is verified by your Worksy account.</p>
            </article>
          </section>
        )}

        <footer className="login-footer">
          <span>Attendance and workforce, thoughtfully managed.</span>
          <button
            type="button"
            className="login-server-button"
            onClick={() => { setServerUrl(getStoredServerUrl()); setTestResult(null); setShowServerModal(true); }}
          >
            <Settings2 size={15} /> Server settings
          </button>
        </footer>
      </main>

      {showServerModal && (
        <ModalPortal className="login-modal-overlay" role="presentation" onMouseDown={(event) => {
          if (event.target === event.currentTarget) setShowServerModal(false);
        }}>
          <section className="login-server-modal" role="dialog" aria-modal="true" aria-labelledby="server-modal-title">
            <header className="login-server-modal-header">
              <span className="login-server-modal-icon"><Globe size={19} /></span>
              <div><span>CONNECTION</span><h2 id="server-modal-title">Server settings</h2></div>
              <button type="button" className="login-modal-close" onClick={() => setShowServerModal(false)} aria-label="Close server settings"><X size={18} /></button>
            </header>
            <p className="login-server-description">Connect this Worksy client to the API server provided by your organization.</p>
            <label className="login-server-label" htmlFor="worksy-server-url">Server base URL</label>
            <input
              id="worksy-server-url"
              type="url"
              className="form-control"
              value={serverUrl}
              onChange={(event) => { setServerUrl(event.target.value); setTestResult(null); }}
              placeholder="https://worksy.company.com"
            />
            {testResult && (
              <div className={`login-server-result${testResult.ok ? ' is-success' : ' is-error'}`} role="status">
                {testResult.ok ? <CheckCircle2 size={16} /> : <Globe size={16} />}
                <span>{testResult.msg}</span>
              </div>
            )}
            <div className="login-server-actions">
              <button type="button" className="btn btn-secondary" onClick={handleTestConnection} disabled={testingServer}>
                {testingServer ? 'Testing connection…' : 'Test connection'}
              </button>
              <button type="button" className="btn btn-ghost" onClick={handleResetServerUrl} title="Reset to the local server URL"><RotateCcw size={15} /> Reset</button>
            </div>
            <footer className="login-server-modal-footer">
              <button type="button" className="btn btn-ghost" onClick={() => setShowServerModal(false)}>Cancel</button>
              <button type="button" className="btn btn-primary" onClick={handleSaveServerUrl}>Save server URL</button>
            </footer>
          </section>
        </ModalPortal>
      )}
    </div>
  );
};
