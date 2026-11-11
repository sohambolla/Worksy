import { IsString, IsNotEmpty, IsEmail, IsNumber, IsOptional, Matches, MaxLength } from 'class-validator';

export class CreateEmployeeDto {
  @IsString()
  @IsNotEmpty()
  full_name!: string;

  @IsEmail({}, { message: 'email must be a valid email address' })
  email!: string;

  @IsString()
  @IsNotEmpty()
  @Matches(/^\d{10}$/, { message: 'phone must contain exactly 10 digits (numbers only)' })
  phone!: string;

  @IsOptional()
  @IsNumber()
  agency_id?: number;

  @IsOptional()
  @IsString()
  @IsNotEmpty()
  agency_name?: string;

  @IsOptional()
  @IsString()
  agency_number?: string;

  @IsString()
  @IsNotEmpty()
  date_of_joining!: string;

  @IsOptional()
  @IsString()
  @MaxLength(140000)
  profile_photo?: string;
}

export class UpdateEmployeeDto {
  @IsOptional()
  @IsString()
  full_name?: string;

  @IsOptional()
  @IsEmail({}, { message: 'email must be a valid email address' })
  email?: string;

  @IsOptional()
  @IsString()
  @Matches(/^\d{10}$/, { message: 'phone must contain exactly 10 digits (numbers only)' })
  phone?: string;

  @IsOptional()
  @IsNumber()
  agency_id?: number;

  @IsOptional()
  @IsString()
  date_of_joining?: string;

  @IsOptional()
  active?: boolean;

  @IsOptional()
  @IsString()
  @MaxLength(140000)
  profile_photo?: string | null;
}
