import React from 'react';

interface LTLogoProps {
  size?: number;
  showText?: boolean;
  className?: string;
}

export const LTLogo: React.FC<LTLogoProps> = ({ size = 36, showText = true, className = '' }) => {
  return (
    <div
      className={className}
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        justifyContent: 'center',
        gap: '0.625rem',
      }}
    >
      {/* Official circular emblem of Larsen & Toubro */}
      <svg
        width={size}
        height={size}
        viewBox="0 0 100 100"
        fill="none"
        xmlns="http://www.w3.org/2000/svg"
        style={{ flexShrink: 0, filter: 'drop-shadow(0 2px 8px rgba(0, 45, 98, 0.45))' }}
      >
        <circle cx="50" cy="50" r="48" fill="#003366" stroke="#0055A5" strokeWidth="2" />
        <circle cx="50" cy="50" r="42" fill="none" stroke="#FFFFFF" strokeWidth="2.5" strokeOpacity="0.85" />
        
        {/* L&T Stylized Emblem Typography */}
        <text
          x="50"
          y="58"
          textAnchor="middle"
          fill="#FFFFFF"
          fontFamily="Arial, Helvetica, sans-serif"
          fontWeight="900"
          fontSize="31"
          letterSpacing="1"
        >
          L&amp;T
        </text>
      </svg>

      {showText && (
        <div style={{ display: 'flex', flexDirection: 'column', textAlign: 'left', lineHeight: 1.15 }}>
          <span
            style={{
              fontSize: '0.875rem',
              fontWeight: 800,
              letterSpacing: '0.08em',
              color: '#FFFFFF',
              textTransform: 'uppercase',
            }}
          >
            Larsen &amp; Toubro
          </span>
          <span
            style={{
              fontSize: '0.6875rem',
              fontWeight: 500,
              letterSpacing: '0.04em',
              color: 'var(--text-muted, #94a3b8)',
            }}
          >
            Attendance &amp; Workforce Portal
          </span>
        </div>
      )}
    </div>
  );
};
