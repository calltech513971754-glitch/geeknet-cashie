import type { ReactNode } from "react";
import { createPortal } from "react-dom";
import { useDialog } from "./common";
import "../biz.css";

/** A question or a result in the middle of the window. Escape and a click outside close it, when closing is allowed. */
export function BizDialog({ title, onClose, children, role = "dialog", className = "" }: { title: string; onClose?: () => void; children: ReactNode; role?: "dialog" | "alertdialog"; className?: string }) {
  const box = useDialog(onClose ?? null);
  return createPortal(
    <div className="drawer-bg" onClick={onClose}>
      <div ref={box} className={`card drawer biz-dialog ${className}`} role={role} aria-modal="true" aria-label={title} onClick={(e) => e.stopPropagation()}>
        <h3>{title}</h3>
        {children}
      </div>
    </div>,
    document.body,
  );
}
