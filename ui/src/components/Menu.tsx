// Pop-up menus and popovers, in the manner of macOS: a translucent panel,
// rows with a checkmark column, closed by a click outside or Escape.
import { createContext, useContext, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { IconCheck } from "./Icons";

const Close = createContext<() => void>(() => {});

function useDismiss(open: boolean, close: () => void, ref: React.RefObject<HTMLElement>) {
  useEffect(() => {
    if (!open) return;
    const down = (e: PointerEvent) => !ref.current?.contains(e.target as Node) && close();
    const key = (e: KeyboardEvent) => e.key === "Escape" && (e.stopPropagation(), close());
    window.addEventListener("pointerdown", down, true);
    window.addEventListener("keydown", key, true);
    return () => {
      window.removeEventListener("pointerdown", down, true);
      window.removeEventListener("keydown", key, true);
    };
  }, [open, close, ref]);
}

/** A button that opens a menu or popover beneath (or above) it. */
export function Popup({
  label,
  button,
  children,
  className = "",
  place = "below",
  align = "start",
  title,
  disabled,
}: {
  label: string;
  button: ReactNode;
  children: ReactNode;
  className?: string;
  place?: "below" | "above";
  align?: "start" | "center" | "end";
  title?: string;
  disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const close = () => setOpen(false);
  useDismiss(open, close, ref);
  // A long list opens on the current value, as a macOS pop-up menu does.
  useLayoutEffect(() => {
    if (open) ref.current?.querySelector('.menu [aria-checked="true"]')?.scrollIntoView({ block: "center" });
  }, [open]);
  return (
    <div className={`popup popup-${place} popup-${align}`} ref={ref}>
      <button className={className} aria-haspopup="menu" aria-expanded={open} aria-label={label} title={title ?? label} disabled={disabled} onClick={() => setOpen((o) => !o)}>
        {button}
      </button>
      {open && (
        <div className="menu" role="menu">
          <Close.Provider value={close}>{children}</Close.Provider>
        </div>
      )}
    </div>
  );
}

export function Item({ checked, onSelect, children, disabled, keep, hint }: { checked?: boolean; onSelect: () => void; children: ReactNode; disabled?: boolean; keep?: boolean; hint?: string }) {
  const close = useContext(Close);
  return (
    <button
      role={checked === undefined ? "menuitem" : "menuitemradio"}
      aria-checked={checked}
      className="menu-item"
      disabled={disabled}
      onClick={() => {
        onSelect();
        if (!keep) close();
      }}
    >
      <span className="menu-check">{checked && <IconCheck />}</span>
      <span className="menu-text">{children}</span>
      {hint && <kbd>{hint}</kbd>}
    </button>
  );
}

export const Separator = () => <div className="menu-sep" role="separator" />;
export const Heading = ({ children }: { children: ReactNode }) => <div className="menu-heading">{children}</div>;

/** A menu at a point, for right-click and long-press. */
export function ContextMenu({ at, onClose, children }: { at: [number, number]; onClose: () => void; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState(at);
  useDismiss(true, onClose, ref);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const r = el.getBoundingClientRect();
    setPos([Math.min(at[0], innerWidth - r.width - 8), Math.min(at[1], innerHeight - r.height - 8)]);
  }, [at]);
  return (
    <div ref={ref} className="menu menu-context" role="menu" style={{ left: pos[0], top: pos[1] }}>
      <Close.Provider value={onClose}>{children}</Close.Provider>
    </div>
  );
}
