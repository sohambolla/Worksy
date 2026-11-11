import React, { useEffect } from 'react';
import { createPortal } from 'react-dom';
import type { HTMLAttributes } from 'react';

type ModalPortalProps = HTMLAttributes<HTMLDivElement>;

let activeModalCount = 0;
let savedRootOverflow = '';
let savedBodyOverflow = '';
let savedBodyPaddingRight = '';

const acquireScrollLock = () => {
  if (activeModalCount === 0) {
    const root = document.documentElement;
    const body = document.body;
    savedRootOverflow = root.style.overflow;
    savedBodyOverflow = body.style.overflow;
    savedBodyPaddingRight = body.style.paddingRight;

    const scrollbarWidth = Math.max(0, window.innerWidth - root.clientWidth);
    root.style.overflow = 'hidden';
    body.style.overflow = 'hidden';
    if (scrollbarWidth > 0) body.style.paddingRight = `${scrollbarWidth}px`;
  }

  activeModalCount += 1;
  let released = false;

  return () => {
    if (released) return;
    released = true;
    activeModalCount = Math.max(0, activeModalCount - 1);
    if (activeModalCount === 0) {
      document.documentElement.style.overflow = savedRootOverflow;
      document.body.style.overflow = savedBodyOverflow;
      document.body.style.paddingRight = savedBodyPaddingRight;
    }
  };
};

export const ModalPortal: React.FC<ModalPortalProps> = ({ className = '', ...props }) => {
  useEffect(() => acquireScrollLock(), []);

  if (typeof document === 'undefined' || !document.body) return null;

  return createPortal(
    <div {...props} className={`modal-overlay ${className}`.trim()} />,
    document.body,
  );
};
