export type CalendarHolidayKind = 'standard' | 'optional';

export interface CalendarHoliday {
  date: string;
  name: string;
  kind: CalendarHolidayKind;
}

export type CalendarMarkerKind =
  | 'standard'
  | 'optional'
  | 'sunday'
  | 'second-saturday'
  | 'fourth-saturday';

export interface CalendarMarker {
  kind: CalendarMarkerKind;
  label: string;
  name: string;
  isNonWorkingDay: boolean;
}

export const CALENDAR_MARKER_STYLES: Record<
  CalendarMarkerKind,
  { background: string; border: string; color: string }
> = {
  standard: {
    background: 'rgba(239, 68, 68, 0.12)',
    border: 'rgba(239, 68, 68, 0.4)',
    color: '#f87171',
  },
  optional: {
    background: 'rgba(59, 130, 246, 0.1)',
    border: 'rgba(59, 130, 246, 0.3)',
    color: '#60a5fa',
  },
  sunday: {
    background: 'rgba(99, 102, 241, 0.14)',
    border: 'rgba(99, 102, 241, 0.4)',
    color: '#a5b4fc',
  },
  'second-saturday': {
    background: 'rgba(99, 102, 241, 0.14)',
    border: 'rgba(99, 102, 241, 0.4)',
    color: '#a5b4fc',
  },
  'fourth-saturday': {
    background: 'rgba(168, 85, 247, 0.14)',
    border: 'rgba(168, 85, 247, 0.4)',
    color: '#c084fc',
  },
};

// Standard and optional dates copied from the 2026 calendar provided by the user.
// Optional holidays remain normal working days unless an agency chooses otherwise.
export const CALENDAR_HOLIDAYS_2026: CalendarHoliday[] = [
  { date: '2026-01-01', name: "New Year's Day", kind: 'standard' },
  { date: '2026-01-14', name: 'Makar Sankranti', kind: 'optional' },
  { date: '2026-01-15', name: 'Pongal', kind: 'optional' },
  { date: '2026-01-26', name: 'Republic Day', kind: 'standard' },
  { date: '2026-02-19', name: 'Chhatrapati Shivaji Maharaj Jayanti', kind: 'optional' },
  { date: '2026-03-03', name: 'Holi', kind: 'standard' },
  { date: '2026-03-19', name: 'Gudi Padwa', kind: 'optional' },
  { date: '2026-03-21', name: 'Ramzan / Eid-ul-Fitr', kind: 'optional' },
  { date: '2026-03-26', name: 'Rama Navami', kind: 'optional' },
  { date: '2026-03-31', name: 'Mahavir Jayanti', kind: 'optional' },
  { date: '2026-04-03', name: 'Good Friday', kind: 'optional' },
  { date: '2026-04-14', name: 'Dr. Ambedkar Jayanti', kind: 'optional' },
  { date: '2026-05-01', name: 'Maharashtra Day', kind: 'standard' },
  { date: '2026-05-27', name: 'Eid-ul-Adha', kind: 'optional' },
  { date: '2026-08-15', name: 'Independence Day', kind: 'standard' },
  { date: '2026-08-26', name: 'Onam / Milad-un-Nabi', kind: 'optional' },
  { date: '2026-08-28', name: 'Raksha Bandhan', kind: 'optional' },
  { date: '2026-09-04', name: 'Janmashtami', kind: 'optional' },
  { date: '2026-09-14', name: 'Ganesh Chaturthi', kind: 'standard' },
  { date: '2026-10-02', name: 'Gandhi Jayanti', kind: 'standard' },
  { date: '2026-10-20', name: 'Dussehra', kind: 'standard' },
  { date: '2026-11-09', name: 'Govardhan Puja', kind: 'optional' },
  { date: '2026-11-10', name: 'Diwali', kind: 'optional' },
  { date: '2026-11-24', name: 'Guru Nanak Jayanti', kind: 'optional' },
  { date: '2026-12-25', name: 'Christmas', kind: 'optional' },
];

export const getCalendarHoliday = (date: string): CalendarHoliday | undefined =>
  CALENDAR_HOLIDAYS_2026.find((holiday) => holiday.date === date);

export const getCalendarMarker = (date: string): CalendarMarker | undefined => {
  const holiday = getCalendarHoliday(date);
  if (holiday?.kind === 'standard') {
    return { kind: 'standard', label: 'Holiday', name: holiday.name, isNonWorkingDay: true };
  }

  const [year, month, day] = date.split('-').map(Number);
  if (year && month && day) {
    const calendarDate = new Date(Date.UTC(year, month - 1, day));
    const isValidDate =
      calendarDate.getUTCFullYear() === year
      && calendarDate.getUTCMonth() === month - 1
      && calendarDate.getUTCDate() === day;

    if (isValidDate && calendarDate.getUTCDay() === 0) {
      return { kind: 'sunday', label: 'Sunday', name: 'Sunday', isNonWorkingDay: true };
    }

    if (isValidDate && calendarDate.getUTCDay() === 6) {
      const saturdayOfMonth = Math.ceil(day / 7);
      if (saturdayOfMonth === 2 || saturdayOfMonth === 4) {
        const ordinal = saturdayOfMonth === 2 ? '2nd' : '4th';
        return {
          kind: saturdayOfMonth === 2 ? 'second-saturday' : 'fourth-saturday',
          label: `${ordinal} Sat`,
          name: `${ordinal} Saturday`,
          isNonWorkingDay: true,
        };
      }
    }
  }

  if (holiday?.kind === 'optional') {
    return { kind: 'optional', label: 'Optional', name: holiday.name, isNonWorkingDay: false };
  }

  return undefined;
};
