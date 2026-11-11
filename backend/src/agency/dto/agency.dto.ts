import { IsString, IsNotEmpty, IsOptional, IsEmail } from 'class-validator';

export class CreateAgencyDto {
  @IsString()
  @IsNotEmpty()
  name!: string;

  @IsOptional()
  @IsString()
  agency_number?: string;

}

export class UpdateAgencyDto {
  @IsOptional()
  @IsString()
  name?: string;

  @IsOptional()
  @IsString()
  agency_number?: string;

  @IsOptional()
  @IsEmail()
  manager_email?: string | null;
}
