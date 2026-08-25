import { Employee } from './employee.entity';
export declare class Organization {
    id: string;
    name: string;
    timezone: string;
    required_working_hours: number;
    half_day_threshold_hours: number;
    end_of_day_cutoff: string;
    sunday_holiday: boolean;
    second_saturday_holiday: boolean;
    fourth_saturday_holiday: boolean;
    active: boolean;
    created_at: Date;
    updated_at: Date;
    employees: Employee[];
}
