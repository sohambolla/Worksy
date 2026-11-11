import React from 'react';
import type { ButtonHTMLAttributes } from 'react';

type GlareButtonProps = ButtonHTMLAttributes<HTMLButtonElement>;

/**
 * Lightweight Worksy adaptation of React Bits' Glare Hover interaction.
 * Keeps native button behavior while adding a short, decorative light sweep.
 */
export const GlareButton: React.FC<GlareButtonProps> = ({ children, className = '', ...props }) => (
  <button {...props} className={`${className} worksy-glare-button`.trim()}>
    <span className="worksy-glare-button__content">{children}</span>
  </button>
);
