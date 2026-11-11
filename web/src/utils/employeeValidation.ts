export const validateEmployeeEmail = (email: string): string | null => {
  const value = email.trim();
  if (!value) return 'Email address is required.';

  const separator = value.indexOf('@');
  const localPart = value.slice(0, separator);
  const domain = value.slice(separator + 1);
  const domainLabels = domain.split('.');
  const validLocal = separator > 0
    && separator === value.lastIndexOf('@')
    && localPart.length <= 64
    && !localPart.startsWith('.')
    && !localPart.endsWith('.')
    && !localPart.includes('..')
    && /^[\p{L}\p{N}!#$%&'*+/=?^_`{|}~.-]+$/u.test(localPart);
  const validDomain = domain.length <= 253
    && domainLabels.length >= 2
    && (domainLabels.at(-1)?.length ?? 0) >= 2
    && domainLabels.every((label) =>
      label.length <= 63 && /^[\p{L}\p{N}](?:[\p{L}\p{N}-]{0,61}[\p{L}\p{N}])?$/u.test(label),
    );

  if (!validLocal || !validDomain) {
    return 'Enter a valid email address (for example, name@example.com).';
  }
  return null;
};

export const validateEmployeePhone = (phone: string): string | null => {
  if (!phone) return 'Phone number is required.';
  if (!/^\d{10}$/.test(phone)) {
    return 'Phone number must contain exactly 10 digits (numbers only).';
  }
  return null;
};
