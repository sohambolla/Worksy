import { IsNumber, IsOptional, IsBoolean, Min } from 'class-validator';

export class CreateLeavePolicyDto {
  @IsNumber()
  agency_id!: number;

  @IsNumber()
  @Min(0)
  leaves_per_month!: number;

  @IsOptional()
  @IsNumber()
  @Min(0.01)
  paid_leave_deduction_days?: number;

  @IsOptional()
  @IsBoolean()
  allow_negative_balance?: boolean;

  @IsOptional()
  @IsNumber()
  leave_year_start_month?: number;

  @IsOptional()
  @IsNumber()
  leave_year_end_month?: number;

  @IsOptional()
  @IsBoolean()
  carry_forward?: boolean;

  @IsOptional()
  @IsNumber()
  max_carry_forward?: number;
}

export class UpdateLeavePolicyDto {
  @IsOptional()
  @IsNumber()
  @Min(0.01)
  paid_leave_deduction_days?: number;

  @IsOptional()
  @IsBoolean()
  allow_negative_balance?: boolean;

  @IsOptional()
  @IsNumber()
  @Min(0)
  leaves_per_month?: number;

  @IsOptional()
  @IsNumber()
  leave_year_start_month?: number;

  @IsOptional()
  @IsNumber()
  leave_year_end_month?: number;

  @IsOptional()
  @IsBoolean()
  carry_forward?: boolean;

  @IsOptional()
  @IsNumber()
  max_carry_forward?: number;
}
