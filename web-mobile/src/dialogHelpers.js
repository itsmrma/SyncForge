import { useCallback, useEffect, useRef, useState } from 'react';

const EXIT_ANIMATION_MS = 160;

// Native light dismiss (backdrop click / Escape) requires the `closedBy`
// IDL attribute; older browsers need manual fallback listeners.
const supportsLightDismiss =
  typeof HTMLDialogElement !== 'undefined' && 'closedBy' in HTMLDialogElement.prototype;

export function prefersReducedMotion() {
  return (
    typeof window !== 'undefined' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches
  );
}

// Runs `update` inside a View Transition when available, falling back to a
// synchronous update when the API is missing or motion is reduced.
export function runViewTransition(update) {
  if (
    prefersReducedMotion() ||
    typeof document === 'undefined' ||
    typeof document.startViewTransition !== 'function'
  ) {
    update();
    return null;
  }
  return document.startViewTransition(update);
}

// Modal dialog state bound to a native `<dialog>` element. Handles the
// light-dismiss fallback and a graceful exit animation when closing.
export function useModalDialog() {
  const dialogRef = useRef(null);
  const [open, setOpen] = useState(false);

  const show = useCallback(() => setOpen(true), []);
  const hide = useCallback(() => setOpen(false), []);

  // Sync React state when the browser dismisses the dialog natively.
  useEffect(() => {
    const el = dialogRef.current;
    if (!el) return undefined;
    const sync = () => setOpen(false);
    el.addEventListener('close', sync);
    return () => el.removeEventListener('close', sync);
  }, []);

  // Open/close the native dialog, with an exit animation fallback when the
  // browser lacks smooth close support.
  useEffect(() => {
    const el = dialogRef.current;
    if (!el) return;
    if (open && !el.open) {
      if (typeof el.showModal === 'function') el.showModal();
      else el.setAttribute('open', '');
    } else if (!open && el.open) {
      const finish = () => {
        if (typeof el.close === 'function') el.close();
        else el.removeAttribute('open');
      };
      if (typeof el.animate === 'function' && !prefersReducedMotion()) {
        el.animate([{ opacity: 1 }, { opacity: 0 }], {
          duration: EXIT_ANIMATION_MS,
          easing: 'ease-out',
        }).finished.then(finish, finish);
      } else {
        finish();
      }
    }
  }, [open]);

  // Light-dismiss fallback: without `closedBy`, treat clicks on the dialog
  // element itself (the backdrop area) and Escape as close requests.
  useEffect(() => {
    const el = dialogRef.current;
    if (!el || supportsLightDismiss || !open) return undefined;
    const onBackdropClick = (event) => {
      if (event.target === el) hide();
    };
    const onKeyDown = (event) => {
      if (event.key === 'Escape') hide();
    };
    el.addEventListener('click', onBackdropClick);
    el.addEventListener('keydown', onKeyDown);
    return () => {
      el.removeEventListener('click', onBackdropClick);
      el.removeEventListener('keydown', onKeyDown);
    };
  }, [open, hide]);

  return { dialogRef, open, show, hide };
}