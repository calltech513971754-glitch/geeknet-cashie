import { useEffect, type ReactNode } from "react";
import { createPortal } from "react-dom";
import "../biz.css";

/** A question or a result in the middle of the window. Escape and a click outside close it, when closing is allowed. */
export function BizDialog({ title, onClose, children, role = "dialog" }: { title: string; onClose?: () => void; children: ReactNode; role?: "dialog" | "alertdialog" }) {
  useEffect(() => {
    if (!onClose) return;
    const esc = (e: KeyboardEvent) => { if (e.key === "Escape") onClose(); };
    window.addEventListener("keydown", esc);
    return () => window.removeEventListener("keydown", esc);
  }, [onClose]);
  return createPortal(
    <div className="drawer-bg" onClick={onClose}>
      <div className="card drawer biz-dialog" role={role} aria-modal="true" aria-label={title} onClick={(e) => e.stopPropagation()}>
        <h3>{title}</h3>
        {children}
      </div>
    </div>,
    document.body,
  );
}
