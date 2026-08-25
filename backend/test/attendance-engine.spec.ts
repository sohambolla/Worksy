import { AttendanceService } from '../src/attendance/attendance.service';
import { CalendarService } from '../src/attendance/calendar.service';
import { AttendanceStatus, Organization } from '../src/entities';

describe('Worksy Attendance Engine & Business Logic Tests', () => {
  let attendanceService: AttendanceService;
  let calendarService: CalendarService;

  const mockOrg: Organization = {
    id: 'org-1',
    name: 'Worksy Tech',
    timezone: 'Asia/Kolkata',
    required_working_hours: 7.0,
    half_day_threshold_hours: 4.0,
    end_of_day_cutoff: '17:10',
    sunday_holiday: true,
    second_saturday_holiday: true,
    fourth_saturday_holiday: true,
    active: true,
    created_at: new Date(),
    updated_at: new Date(),
    employees: [],
  };

  beforeEach(() => {
    // Create lightweight instances for calculation testing
    attendanceService = new AttendanceService(
      {} as any,
      {} as any,
      {} as any,
      {} as any,
      { notifyAttendanceUpdate: jest.fn() } as any,
    );
    calendarService = new CalendarService(
      {} as any,
      {} as any,
      {} as any,
      {} as any,
      {} as any,
    );
  });

  describe('Working Hours & Status Calculations', () => {
    // Test 1: 09:00 -> 16:00 (7 hours = 420 mins) -> Expected: PRESENT
    it('Test 1: should mark PRESENT when working duration is at least 7 hours (420 minutes)', () => {
      const status = attendanceService.calculateAttendanceStatus(420, mockOrg);
      expect(status).toBe(AttendanceStatus.PRESENT);
    });

    it('Test 1b: should mark PRESENT when working duration exceeds 7 hours (e.g., 8 hours / 480 mins)', () => {
      const status = attendanceService.calculateAttendanceStatus(480, mockOrg);
      expect(status).toBe(AttendanceStatus.PRESENT);
    });

    // Test 2: 09:00 -> 15:00 (6 hours = 360 mins) -> Expected: HALF DAY
    it('Test 2: should mark HALF DAY when working duration is between 4 and 7 hours (e.g., 6 hours / 360 mins)', () => {
      const status = attendanceService.calculateAttendanceStatus(360, mockOrg);
      expect(status).toBe(AttendanceStatus.HALF_DAY);
    });

    it('Test 2b: should mark HALF DAY when working exactly 4 hours (240 minutes)', () => {
      const status = attendanceService.calculateAttendanceStatus(240, mockOrg);
      expect(status).toBe(AttendanceStatus.HALF_DAY);
    });
  });

  describe('Holiday Rules Engine', () => {
    // Test 5: Sunday -> Expected: HOLIDAY
    it('Test 5: should mark every Sunday as a HOLIDAY', () => {
      // 2026-08-02 is a Sunday
      const sunday1 = new Date(2026, 7, 2);
      expect(sunday1.getDay()).toBe(0);
      expect(calendarService.isDynamicHoliday(sunday1, mockOrg)).toBe(true);

      // 2026-08-09 is a Sunday
      const sunday2 = new Date(2026, 7, 9);
      expect(calendarService.isDynamicHoliday(sunday2, mockOrg)).toBe(true);
    });

    // Test 6: 2nd Saturday -> Expected: HOLIDAY
    it('Test 6: should mark 2nd Saturday as a HOLIDAY', () => {
      // August 2026:
      // 1st Sat = Aug 1
      // 2nd Sat = Aug 8
      const secondSat = new Date(2026, 7, 8);
      expect(secondSat.getDay()).toBe(6);
      expect(calendarService.getSaturdayNumber(secondSat)).toBe(2);
      expect(calendarService.isDynamicHoliday(secondSat, mockOrg)).toBe(true);
    });

    // Test 7: 4th Saturday -> Expected: HOLIDAY
    it('Test 7: should mark 4th Saturday as a HOLIDAY', () => {
      // August 2026:
      // 4th Sat = Aug 22
      const fourthSat = new Date(2026, 7, 22);
      expect(fourthSat.getDay()).toBe(6);
      expect(calendarService.getSaturdayNumber(fourthSat)).toBe(4);
      expect(calendarService.isDynamicHoliday(fourthSat, mockOrg)).toBe(true);
    });

    // Test 8: 1st, 3rd, 5th Saturday -> Expected: NORMAL WORKING DAY (not a holiday)
    it('Test 8: should mark 1st, 3rd, and 5th Saturdays as normal working days', () => {
      // Aug 1 (1st Sat)
      const firstSat = new Date(2026, 7, 1);
      expect(calendarService.getSaturdayNumber(firstSat)).toBe(1);
      expect(calendarService.isDynamicHoliday(firstSat, mockOrg)).toBe(false);

      // Aug 15 (3rd Sat)
      const thirdSat = new Date(2026, 7, 15);
      expect(calendarService.getSaturdayNumber(thirdSat)).toBe(3);
      expect(calendarService.isDynamicHoliday(thirdSat, mockOrg)).toBe(false);

      // Aug 29 (5th Sat)
      const fifthSat = new Date(2026, 7, 29);
      expect(calendarService.getSaturdayNumber(fifthSat)).toBe(5);
      expect(calendarService.isDynamicHoliday(fifthSat, mockOrg)).toBe(false);
    });
  });

  describe('Month and Year Calculations', () => {
    // Test 11: December -> January rollover
    it('Test 11: should correctly handle month and year transitions', () => {
      const decDate = new Date(2026, 11, 31); // Dec 31, 2026
      const janDate = new Date(decDate.getFullYear(), decDate.getMonth() + 1, 1); // Jan 1, 2027
      expect(janDate.getFullYear()).toBe(2027);
      expect(janDate.getMonth()).toBe(0); // January
    });

    // Test 12: February Leap Year calculation
    it('Test 12: should handle February days correctly for leap and non-leap years', () => {
      const feb2024 = new Date(2024, 2, 0).getDate(); // Leap year
      expect(feb2024).toBe(29);

      const feb2025 = new Date(2025, 2, 0).getDate(); // Non-leap year
      expect(feb2025).toBe(28);

      const feb2026 = new Date(2026, 2, 0).getDate(); // Non-leap year
      expect(feb2026).toBe(28);

      const feb2028 = new Date(2028, 2, 0).getDate(); // Leap year
      expect(feb2028).toBe(29);
    });
  });
});
