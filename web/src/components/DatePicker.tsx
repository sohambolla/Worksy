import React, { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { CalendarDays, ChevronLeft, ChevronRight } from 'lucide-react';

interface DatePickerProps {
  id?: string;
  value: string;
  onChange: (value: string) => void;
  className?: string;
  style?: React.CSSProperties;
  required?: boolean;
  disabled?: boolean;
  ariaLabel?: string;
}

interface MonthCursor {
  year: number;
  month: number;
}

const pad2 = (value: number) => String(value).padStart(2, '0');

const parseIsoDate = (value: string): Date | null => {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
  if (!match) return null;
  const [, yearText, monthText, dayText] = match;
  const year = Number(yearText);
  const month = Number(monthText);
  const day = Number(dayText);
  const date = new Date(year, month - 1, day);
  return date.getFullYear() === year && date.getMonth() === month - 1 && date.getDate() === day ? date : null;
};

const parseDisplayDate = (value: string): string | null => {
  const match = /^(\d{2})-(\d{2})-(\d{4})$/.exec(value.trim());
  if (!match) return null;
  const [, dayText, monthText, yearText] = match;
  const date = new Date(Number(yearText), Number(monthText) - 1, Number(dayText));
  if (date.getFullYear() !== Number(yearText) || date.getMonth() !== Number(monthText) - 1 || date.getDate() !== Number(dayText)) return null;
  return `${yearText}-${monthText}-${dayText}`;
};

const toDisplayDate = (value: string) => {
  const date = parseIsoDate(value);
  return date ? `${pad2(date.getDate())}-${pad2(date.getMonth() + 1)}-${date.getFullYear()}` : '';
};

const toIsoDate = (date: Date) => `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}`;

export const DatePicker: React.FC<DatePickerProps> = ({
  id,
  value,
  onChange,
  className = '',
  style,
  required = false,
  disabled = false,
  ariaLabel = 'Choose date',
}) => {
  const inputRef = useRef<HTMLInputElement>(null);
  const triggerRef = useRef<HTMLDivElement>(null);
  const calendarRef = useRef<HTMLDivElement>(null);
  const shouldFocusCalendarRef = useRef(false);
  const [draft, setDraft] = useState(() => toDisplayDate(value));
  const [lastSyncedValue, setLastSyncedValue] = useState(value);
  const [isOpen, setIsOpen] = useState(false);
  const [today] = useState(() => new Date());
  const [monthCursor, setMonthCursor] = useState<MonthCursor>(() => {
    const selected = parseIsoDate(value) ?? new Date();
    return { year: selected.getFullYear(), month: selected.getMonth() };
  });
  const [calendarPosition, setCalendarPosition] = useState<React.CSSProperties>({ visibility: 'hidden' });

  if (value !== lastSyncedValue) {
    setLastSyncedValue(value);
    setDraft(toDisplayDate(value));
  }

  useEffect(() => {
    inputRef.current?.setCustomValidity('');
  }, [value]);

  useEffect(() => {
    if (!isOpen) return;

    const updatePosition = () => {
      const anchor = triggerRef.current?.getBoundingClientRect();
      if (!anchor) return;
      const width = Math.min(292, window.innerWidth - 20);
      const height = 354;
      const margin = 10;
      const left = Math.max(margin, Math.min(anchor.left, window.innerWidth - width - margin));
      const spaceBelow = window.innerHeight - anchor.bottom;
      const top = spaceBelow >= height + margin
        ? anchor.bottom + 6
        : Math.max(margin, anchor.top - height - 6);
      setCalendarPosition({ position: 'fixed', top, left, zIndex: 2200, visibility: 'visible' });
    };

    const frame = window.requestAnimationFrame(() => {
      updatePosition();
      if (shouldFocusCalendarRef.current) {
        const selectedDay = calendarRef.current?.querySelector<HTMLButtonElement>('.worksy-date-days button.is-selected');
        const todayDay = calendarRef.current?.querySelector<HTMLButtonElement>('.worksy-date-days button.is-today');
        (selectedDay ?? todayDay)?.focus();
      }
      shouldFocusCalendarRef.current = false;
    });
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target as Node;
      if (!triggerRef.current?.contains(target) && !calendarRef.current?.contains(target)) setIsOpen(false);
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        setIsOpen(false);
        inputRef.current?.focus();
      }
    };

    document.addEventListener('pointerdown', onPointerDown);
    document.addEventListener('keydown', onKeyDown);
    window.addEventListener('resize', updatePosition);
    window.addEventListener('scroll', updatePosition, true);
    return () => {
      window.cancelAnimationFrame(frame);
      document.removeEventListener('pointerdown', onPointerDown);
      document.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('resize', updatePosition);
      window.removeEventListener('scroll', updatePosition, true);
    };
  }, [isOpen]);

  const openCalendar = (focusCalendar = false) => {
    if (disabled) return;
    shouldFocusCalendarRef.current = focusCalendar;
    const draftIso = parseDisplayDate(draft);
    const initial = parseIsoDate(value) ?? (draftIso ? parseIsoDate(draftIso) : null) ?? new Date();
    setMonthCursor({ year: initial.getFullYear(), month: initial.getMonth() });
    setIsOpen(true);
  };

  const moveMonth = (amount: number) => {
    setMonthCursor(({ year, month }) => {
      const date = new Date(year, month + amount, 1);
      return { year: date.getFullYear(), month: date.getMonth() };
    });
  };

  const chooseDate = (date: Date) => {
    const nextValue = toIsoDate(date);
    setDraft(toDisplayDate(nextValue));
    inputRef.current?.setCustomValidity('');
    onChange(nextValue);
    setIsOpen(false);
    inputRef.current?.focus();
  };

  const handleDraftChange = (nextDraft: string) => {
    setDraft(nextDraft);
    setIsOpen(false);
    const parsed = parseDisplayDate(nextDraft);
    inputRef.current?.setCustomValidity(nextDraft && !parsed ? 'Enter a valid date as DD-MM-YYYY.' : '');
    if (!nextDraft) onChange('');
    else if (parsed) onChange(parsed);
  };

  const firstWeekday = new Date(monthCursor.year, monthCursor.month, 1).getDay();
  const daysInMonth = new Date(monthCursor.year, monthCursor.month + 1, 0).getDate();
  const cells = Array.from({ length: firstWeekday + daysInMonth }, (_, index) => index < firstWeekday ? null : index - firstWeekday + 1);
  const todayIso = toIsoDate(today);
  const monthTitle = new Date(monthCursor.year, monthCursor.month, 1).toLocaleDateString(undefined, { month: 'long', year: 'numeric' });

  return (
    <>
      <div ref={triggerRef} className="worksy-date-picker" style={style?.width ? { width: style.width } : undefined}>
        <input
          ref={inputRef}
          id={id}
          type="text"
          inputMode="numeric"
          autoComplete="off"
          className={`form-control worksy-date-input ${className}`.trim()}
          style={style}
          value={draft}
          onChange={(event) => handleDraftChange(event.target.value)}
          onFocus={() => { inputRef.current?.setCustomValidity(draft && !parseDisplayDate(draft) ? 'Enter a valid date as DD-MM-YYYY.' : ''); }}
          onKeyDown={(event) => {
            if (event.key === 'Enter' || event.key === 'ArrowDown') {
              event.preventDefault();
              openCalendar(true);
            }
          }}
          onClick={() => openCalendar(false)}
          placeholder="DD-MM-YYYY"
          pattern="\d{2}-\d{2}-\d{4}"
          aria-label={ariaLabel}
          aria-haspopup="dialog"
          aria-expanded={isOpen}
          required={required}
          disabled={disabled}
        />
        <button type="button" className="worksy-date-open" aria-label={isOpen ? 'Close calendar' : 'Open calendar'} aria-expanded={isOpen} onClick={(event) => openCalendar(event.detail === 0)} disabled={disabled}>
          <CalendarDays size={17} />
        </button>
      </div>

      {isOpen && createPortal(
        <div ref={calendarRef} className="worksy-date-calendar" style={calendarPosition} role="dialog" aria-label={`Choose date, ${monthTitle}`}>
          <div className="worksy-date-calendar-header">
            <strong>{monthTitle}</strong>
            <div>
              <button type="button" aria-label="Previous month" onClick={() => moveMonth(-1)}><ChevronLeft size={17} /></button>
              <button type="button" aria-label="Next month" onClick={() => moveMonth(1)}><ChevronRight size={17} /></button>
            </div>
          </div>
          <div className="worksy-date-weekdays" aria-hidden="true">
            {['Su', 'Mo', 'Tu', 'We', 'Th', 'Fr', 'Sa'].map((day) => <span key={day}>{day}</span>)}
          </div>
          <div className="worksy-date-days">
            {cells.map((day, index) => {
              if (day === null) return <span key={`empty-${index}`} aria-hidden="true" />;
              const date = new Date(monthCursor.year, monthCursor.month, day);
              const isoDate = toIsoDate(date);
              const isSelected = isoDate === value;
              const isToday = isoDate === todayIso;
              return (
                <button
                  key={isoDate}
                  type="button"
                  className={`${isSelected ? 'is-selected ' : ''}${isToday ? 'is-today' : ''}`.trim()}
                  aria-label={date.toLocaleDateString(undefined, { weekday: 'long', year: 'numeric', month: 'long', day: 'numeric' })}
                  aria-pressed={isSelected}
                  onClick={() => chooseDate(date)}
                >
                  {day}
                </button>
              );
            })}
          </div>
          <footer className="worksy-date-calendar-footer">
            {!required && <button type="button" onClick={() => { setDraft(''); onChange(''); setIsOpen(false); }}>Clear</button>}
            <button type="button" onClick={() => chooseDate(today)}>Today</button>
          </footer>
        </div>,
        document.body,
      )}
    </>
  );
};
