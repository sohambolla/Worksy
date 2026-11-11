import React, { useState } from 'react';

interface EmployeeAvatarProps {
  name: string;
  photo?: string | null;
  size?: number;
  radius?: number;
}

export const EmployeeAvatar: React.FC<EmployeeAvatarProps> = ({
  name,
  photo,
  size = 36,
  radius = 10,
}) => {
  const [failedPhoto, setFailedPhoto] = useState<string | null>(null);
  const showPhoto = Boolean(photo) && photo !== failedPhoto;

  return (
    <div
      aria-label={`${name} profile photo`}
      style={{
        width: size,
        height: size,
        flex: `0 0 ${size}px`,
        borderRadius: radius,
        overflow: 'hidden',
        background: 'var(--gradient-brand)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        fontWeight: 700,
        color: '#fff',
        fontSize: Math.max(12, size * 0.39),
      }}
    >
      {showPhoto ? (
        <img
          src={photo!}
          alt=""
          onError={() => setFailedPhoto(photo || null)}
          style={{ width: '100%', height: '100%', objectFit: 'cover' }}
        />
      ) : (
        name.trim().charAt(0).toUpperCase() || '?'
      )}
    </div>
  );
};
