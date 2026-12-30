import { useEffect, useState } from 'react';
import modules, { MANAGE_META_IDS, SYNC_MERGE_IDS } from './modules.js';
import { Icon } from './icons.jsx';
import { api } from './api.js';
import { runViewTransition, useModalDialog } from './dialogHelpers.js';

function getModuleById(id) {
  return modules.find((mod) => mod.id === id) ?? null;
}

function ModuleCard({ mod }) {
  return (
    <li className="card">
      <span className="card-icon">
        <Icon name={mod.icon} size={20} />
      </span>
      <div>
        <strong>{mod.title}</strong>
        <p>{mod.desc}</p>
      </div>
    </li>
  );
}

function ModuleGroup({ title, ids }) {
  return (
    <section>
      <h2>{title}</h2>
      <ul>
        {ids.map((id) => {
          const mod = getModuleById(id);
          return mod ? <ModuleCard key={mod.id} mod={mod} /> : null;
        })}
      </ul>
    </section>
  );
}

export default function App() {
  const [health, setHealth] = useState(null);
  const [eventStatus, setEventStatus] = useState('connecting');
  const dialog = useModalDialog();

  useEffect(() => {
    let active = true;
    api
      .health()
      .then((result) => {
        if (active) setHealth(result);
      })
      .catch(() => {
        if (active) setHealth(null);
      });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    const disconnect = api.connectEvents(() => {}, setEventStatus);
    return disconnect;
  }, []);

  const toggleSettings = () => runViewTransition(dialog.open ? dialog.hide : dialog.show);

  return (
    <main>
      <header>
        <img src="./icon.svg" alt="" width={28} height={28} />
        <h1>SyncForge</h1>
        <button type="button" onClick={toggleSettings} aria-label="Settings">
          <Icon name="settings" size={20} />
        </button>
      </header>
      <p className="status">
        Backend: {health ? `v${health.version}` : 'offline'} · Events: {eventStatus}
      </p>
      <ModuleGroup title="Manage & Metadata" ids={MANAGE_META_IDS} />
      <ModuleGroup title="Sync & Merge" ids={SYNC_MERGE_IDS} />
      <dialog ref={dialog.dialogRef} className="sheet">
        <div className="sheet-head">
          <h2>Settings</h2>
          <button type="button" onClick={dialog.hide} aria-label="Close">
            <Icon name="close" size={18} />
          </button>
        </div>
        <p>Backend version: {health ? health.version : 'unreachable'}</p>
        <p>Event stream: {eventStatus}</p>
      </dialog>
    </main>
  );
}