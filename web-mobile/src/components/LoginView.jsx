import { useState } from 'react';
import { api, ApiError } from '../api.js';
import { Icon } from '../icons.jsx';

// Clean single-password sign-in screen shown while the backend requires
// authentication and no valid session exists yet.
export default function LoginView({ onSuccess }) {
  const [password, setPassword] = useState('');
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);

  const submit = async (event) => {
    event.preventDefault();
    if (busy || password.length === 0) return;
    setBusy(true);
    setError('');
    try {
      await api.login(password);
      setPassword('');
      onSuccess();
    } catch (err) {
      if (err instanceof ApiError && err.status === 401) {
        setError('Incorrect password. Try again.');
      } else {
        setError('Sign-in failed. Check the backend connection and retry.');
      }
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="login-screen">
      <form className="login-card" onSubmit={submit}>
        <div className="login-brand">
          <img src="./icon.svg" alt="" width={40} height={40} />
          <h1>SyncForge</h1>
        </div>
        <p className="login-copy">
          This web server is password-protected. Enter the configured password
          to open your media workspace.
        </p>
        <div className="field">
          <label className="field-label" htmlFor="login-password">
            Password
          </label>
          <input
            id="login-password"
            className="input mono"
            type="password"
            autoComplete="current-password"
            inputMode="text"
            value={password}
            onChange={(event) => setPassword(event.target.value)}
            placeholder="Server password"
            disabled={busy}
          />
          {error ? <p className="field-error">{error}</p> : null}
        </div>
        <button type="submit" className="btn btn-primary btn-block" disabled={busy || password.length === 0}>
          {busy ? (
            <>
              <Icon name="refresh" size={16} />
              Signing in
            </>
          ) : (
            <>
              <Icon name="check" size={16} />
              Sign in
            </>
          )}
        </button>
      </form>
    </div>
  );
}