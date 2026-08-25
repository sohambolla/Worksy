// Shared Types for Worksy Application

export type AttendanceType =
  | 'OFFICE'
  | 'WORK_FROM_HOME'
  | 'CLIENT_SITE'
  | 'FIELD_WORK'
  | 'BUSINESS_TRAVEL'
  | 'OTHER';

export type AttendanceStatus =
  | 'PRESENT'
  | 'HALF_DAY'
  | 'ABSENT'
  | 'MISSING_CHECKOUT'
  | 'PAID_LEAVE'
  | 'COMP_OFF'
  | 'HOLIDAY'
  | 'WFH'
  | 'WORKING';

export type RegularizationStatus = 'NONE' | 'PENDING' | 'APPROVED' | 'REJECTED';
export type RegularizationType =
  | 'ATTENDANCE_CORRECTION'
  | 'LEAVE_REGULARIZATION'
  | 'COMP_OFF_REGULARIZATION';

export type LeaveRequestStatus = 'PENDING' | 'APPROVED' | 'REJECTED' | 'CANCELLED';

export interface LocationCoords {
  latitude: number;
  longitude: number;
  accuracy: number; // meters
  altitude?: number | null;
  speed?: number | null;
  heading?: number | null;
}

export interface AttendanceLocationRecord {
  id: string;
  attendance_id: string;
  employee_id: string;
  event_type: 'CHECK_IN' | 'CHECK_OUT';
  latitude: number;
  longitude: number;
  accuracy: number;
  captured_at: string;
  address?: string;
  device_id?: string;
  device_model?: string;
}

export interface UserProfile {
  id: string;
  employee_code: string;
  name: string;
  first_name?: string;
  last_name?: string;
  email: string;
  phone?: string;
  department?: string;
  designation?: string;
  date_of_birth?: string;
  joining_date?: string;
  role?: string;
  profile_photo_url?: string;
  organization?: {
    id: string;
    name: string;
    timezone: string;
    required_working_hours?: number;
    half_day_threshold_hours?: number;
    end_of_day_cutoff?: string;
  } | null;
}

export interface AttendanceRecord {
  id: string;
  employee_id: string;
  date: string;
  attendance_type: AttendanceType;
  check_in_at: string | null;
  check_out_at: string | null;
  total_minutes: number | null;
  status: AttendanceStatus;
  client_site_name: string | null;
  regularization_status: RegularizationStatus;
  locations?: AttendanceLocationRecord[];
  created_at: string;
  updated_at: string;
}

export interface CheckInPayload {
  attendance_type: AttendanceType;
  client_site_name?: string;
  latitude: number;
  longitude: number;
  accuracy: number;
  device_id?: string;
  device_model?: string;
}

export interface CheckOutPayload {
  latitude: number;
  longitude: number;
  accuracy: number;
  device_id?: string;
  device_model?: string;
}

export interface CalendarDayItem {
  date: string;
  day_of_week: number;
  type: 'WORKING_DAY' | 'HOLIDAY' | 'CUSTOM_HOLIDAY';
  status: AttendanceStatus | string | null;
  attendance_type?: string | null;
  check_in_at?: string | null;
  check_out_at?: string | null;
  total_minutes?: number | null;
  client_site_name?: string | null;
  holiday_name?: string | null;
}

export interface CalendarResponse {
  month: string;
  days: CalendarDayItem[];
}

export interface LeaveBalanceItem {
  id: string;
  leave_type: string;
  leave_type_name: string;
  total: number;
  used: number;
  pending: number;
  available: number;
}

export interface LeaveRequestItem {
  id: string;
  leave_type: string;
  leave_type_name: string;
  start_date: string;
  end_date: string;
  days: number;
  reason: string;
  status: LeaveRequestStatus;
  created_at: string;
}

export interface RegularizationRequestItem {
  id: string;
  date: string;
  type: RegularizationType;
  reason: string;
  expected_check_in?: string;
  expected_check_out?: string;
  status: 'PENDING' | 'APPROVED' | 'REJECTED';
  created_at: string;
}
