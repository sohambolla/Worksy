import { Injectable, BadRequestException, NotFoundException } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository, DataSource } from 'typeorm';
import * as bcrypt from 'bcrypt';
import * as ExcelJS from 'exceljs';
import { Agency, Employee, User, UserRole } from '../entities';

const normalizeHeader = (value: unknown) => String(value ?? '').trim().toLowerCase().replace(/[^a-z0-9]/g, '');

const validateProfilePhoto = (value?: string | null): string | null | undefined => {
  if (value === undefined) return undefined;
  if (value === null || !value.trim()) return null;
  const photo = value.trim();
  if (photo.length > 140000) {
    throw new BadRequestException('Profile photo data must be smaller than 100 KB.');
  }
  const embeddedPhoto = /^data:image\/(?:jpeg|png|webp);base64,([a-z\d+/]+=*)$/i.exec(photo);
  if (embeddedPhoto) {
    const base64 = embeddedPhoto[1];
    const padding = base64.endsWith('==') ? 2 : base64.endsWith('=') ? 1 : 0;
    const imageBytes = Math.floor((base64.length * 3) / 4) - padding;
    if (imageBytes >= 100 * 1024) {
      throw new BadRequestException('Profile images must be smaller than 100 KB.');
    }
    return photo;
  }

  let url: URL;
  try {
    url = new URL(photo);
  } catch {
    throw new BadRequestException('Profile Photo URL must be a valid HTTPS image URL.');
  }
  if (url.protocol !== 'https:') {
    throw new BadRequestException('Profile Photo URL must use HTTPS.');
  }
  return url.toString();
};

const cellText = (value: any): string => {
  if (value === null || value === undefined) return '';
  if (value instanceof Date) return value.toISOString().slice(0, 10);
  if (typeof value === 'number') return Number.isInteger(value) ? String(value) : String(value).replace(/\.0$/, '');
  if (typeof value === 'object') {
    if (typeof value.text === 'string') return value.text.trim();
    if (Array.isArray(value.richText)) return value.richText.map((part: any) => part.text || '').join('').trim();
    if (value.result !== undefined) return cellText(value.result);
  }
  return String(value).trim();
};

const cellDate = (value: any): string | null => {
  if (value instanceof Date && !Number.isNaN(value.getTime())) return value.toISOString().slice(0, 10);
  if (typeof value === 'number' && Number.isFinite(value)) {
    const date = new Date(Date.UTC(1899, 11, 30) + Math.round(value * 24 * 60 * 60 * 1000));
    return Number.isNaN(date.getTime()) ? null : date.toISOString().slice(0, 10);
  }

  const text = cellText(value);
  const isoMatch = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(text);
  const localMatch = /^(\d{1,2})[/.\-](\d{1,2})[/.\-](\d{4})$/.exec(text);
  let year: number;
  let month: number;
  let day: number;
  if (isoMatch) {
    [, year, month, day] = isoMatch.map(Number) as [number, number, number, number];
  } else if (localMatch) {
    [, day, month, year] = localMatch.map(Number) as [number, number, number, number];
  } else {
    return null;
  }

  const date = new Date(Date.UTC(year, month - 1, day));
  if (date.getUTCFullYear() !== year || date.getUTCMonth() !== month - 1 || date.getUTCDate() !== day) return null;
  return date.toISOString().slice(0, 10);
};

@Injectable()
export class EmployeeService {
  constructor(
    @InjectRepository(Employee)
    private readonly employeeRepo: Repository<Employee>,
    @InjectRepository(User)
    private readonly userRepo: Repository<User>,
    private readonly dataSource: DataSource,
  ) {}

  async createEmployee(data: {
    full_name: string;
    email: string;
    phone: string;
    agency_id?: number;
    agency_name?: string;
    agency_number?: string;
    date_of_joining: string;
    profile_photo?: string | null;
  }) {
    if (!data.agency_id && !data.agency_name?.trim()) {
      throw new BadRequestException('Select an existing agency or enter a new agency name');
    }

    const normalizedEmail = data.email.trim().toLowerCase();
    const existingEmail = await this.employeeRepo
      .createQueryBuilder('employee')
      .where('LOWER(employee.email) = :email', { email: normalizedEmail })
      .getOne();
    if (existingEmail) {
      throw new BadRequestException('An employee with this email already exists');
    }

    // Generate username from full name (FirstNameLastName in lowercase, no spaces)
    const nameParts = data.full_name.trim().split(/\s+/);
    let username = nameParts.join('').toLowerCase();

    // Check for duplicate username and append number if needed
    let finalUsername = username;
    let counter = 1;
    while (await this.userRepo.findOne({ where: { username: finalUsername } })) {
      finalUsername = `${username}${counter}`;
      counter++;
    }

    return this.dataSource.transaction(async (manager) => {
      let agencyId = data.agency_id;
      if (!agencyId && data.agency_name?.trim()) {
        const agencyRepo = manager.getRepository(Agency);
        const agencyName = data.agency_name.trim();
        let agency = await agencyRepo
          .createQueryBuilder('agency')
          .where('LOWER(agency.name) = :name', { name: agencyName.toLowerCase() })
          .getOne();
        if (!agency) {
          agency = await agencyRepo.save(agencyRepo.create({
            name: agencyName,
            agency_number: data.agency_number?.trim() || null,
          }));
        }
        agencyId = agency.id;
      }
      if (!agencyId) throw new BadRequestException('Select an existing agency or enter a new agency name');

      const agency = await manager.getRepository(Agency).findOne({
        where: { id: agencyId, active: true },
      });
      if (!agency) throw new NotFoundException('Agency not found');

      // Create employee record
      const employee = manager.create(Employee, {
        full_name: data.full_name.trim(),
        email: data.email.toLowerCase(),
        phone: data.phone,
        agency_id: agency.id,
        date_of_joining: data.date_of_joining,
        profile_photo: validateProfilePhoto(data.profile_photo) ?? null,
      });
      const savedEmployee = await manager.save(employee);

      // Create user account (password = phone number)
      const passwordHash = await bcrypt.hash(data.phone, 10);
      const user = manager.create(User, {
        username: finalUsername,
        password_hash: passwordHash,
        role: UserRole.EMPLOYEE,
        employee_id: savedEmployee.id,
        must_change_password: true,
      });
      const savedUser = await manager.save(user);

      return {
        employee: savedEmployee,
        user: {
          id: savedUser.id,
          username: savedUser.username,
          role: savedUser.role,
        },
        initial_credentials: {
          username: finalUsername,
          default_password: data.phone,
        },
      };
    });
  }

  async createEmployeeImportTemplate(): Promise<Buffer> {
    const workbook = new ExcelJS.Workbook();
    workbook.creator = 'Worksy';
    const worksheet = workbook.addWorksheet('Employees');
    worksheet.columns = [
      { header: 'Full Name', key: 'full_name', width: 28 },
      { header: 'Email', key: 'email', width: 32 },
      { header: 'Phone', key: 'phone', width: 18 },
      { header: 'Agency Name', key: 'agency_name', width: 26 },
      { header: 'Agency Number', key: 'agency_number', width: 18 },
      { header: 'Date of Joining', key: 'date_of_joining', width: 20 },
      { header: 'Profile Photo URL or Inserted Image (Optional)', key: 'profile_photo', width: 48 },
    ];
    worksheet.getRow(1).font = { bold: true, color: { argb: 'FFFFFFFF' } };
    worksheet.getRow(1).fill = { type: 'pattern', pattern: 'solid', fgColor: { argb: 'FF5145CD' } };
    worksheet.views = [{ state: 'frozen', ySplit: 1 }];
    worksheet.addRows(Array.from({ length: 25 }, () => []));
    for (let row = 2; row <= 26; row += 1) worksheet.getRow(row).height = 72;

    const instructions = workbook.addWorksheet('Instructions');
    instructions.addRows([
      ['Employee import instructions'],
      ['Complete one employee per row on the Employees sheet. Keep the header row unchanged.'],
      ['Required: Full Name, Email, Phone, Agency Name, Date of Joining.'],
      ['Phone must contain exactly 10 digits. It will also be the employee temporary password.'],
      ['Use an existing agency name or enter a new one; a new agency will be created automatically.'],
      ['Date of Joining accepts Excel dates, YYYY-MM-DD, or DD/MM/YYYY.'],
      ['In the photo column, enter a direct HTTPS image URL to an image under 100 KB OR insert one JPEG/PNG image anchored inside that employee row. Do not use both.'],
      ['Inserted images are checked during import and must be smaller than 100 KB. Admins can upload private photos from Add/Edit Employee.'],
      ['Rows with errors are skipped and listed after import; valid rows are still imported.'],
    ]);
    instructions.getRow(1).font = { bold: true, size: 14 };
    instructions.getColumn(1).width = 105;

    return Buffer.from(await workbook.xlsx.writeBuffer());
  }

  async importEmployeesFromExcel(buffer: Buffer) {
    const workbook = new ExcelJS.Workbook();
    try {
      await workbook.xlsx.load(buffer as any);
    } catch {
      throw new BadRequestException('Could not read this Excel file. Please upload a valid .xlsx workbook.');
    }

    const worksheet = workbook.worksheets[0];
    if (!worksheet || worksheet.rowCount < 1) {
      throw new BadRequestException('The workbook does not contain an Employees sheet with a header row.');
    }

    const headers = new Map<string, number>();
    const headerRow = worksheet.getRow(1);
    for (let column = 1; column <= headerRow.cellCount; column += 1) {
      headers.set(normalizeHeader(cellText(headerRow.getCell(column).value)), column);
    }

    const aliases: Record<string, string[]> = {
      full_name: ['fullname', 'employeename', 'empname', 'name'],
      email: ['email', 'emailaddress', 'employeeemail'],
      phone: ['phone', 'phonenumber', 'mobile', 'mobileno', 'mobilenumber', 'contact', 'contactnumber'],
      agency_name: ['agencyname', 'agency', 'companyname', 'company'],
      agency_number: ['agencynumber', 'agencyno'],
      agency_id: ['agencyid'],
      date_of_joining: ['dateofjoining', 'joiningdate', 'doj', 'datejoined'],
      profile_photo: [
        'profilephotourl',
        'profilephotourloptional',
        'profilephotourlorinsertedimageoptional',
        'photourl',
        'profilephoto',
      ],
    };
    const columns: Record<string, number | undefined> = {};
    for (const [field, options] of Object.entries(aliases)) {
      columns[field] = options.map((name) => headers.get(name)).find((index) => index !== undefined);
    }

    const requiredFields = ['full_name', 'email', 'phone', 'date_of_joining'];
    if (columns.agency_name === undefined && columns.agency_id === undefined) requiredFields.push('agency_name');
    const missing = requiredFields.filter((field) => columns[field] === undefined);
    if (missing.length > 0) {
      throw new BadRequestException(
        `Missing required columns: ${missing.map((field) => field.replaceAll('_', ' ')).join(', ')}. Download the template for the expected format.`,
      );
    }

    const credentials: { employee_name: string; username: string; default_password: string }[] = [];
    const errors: { row: number; message: string }[] = [];
    const seenEmails = new Set<string>();
    let created = 0;
    const embeddedPhotos = new Map<number, string>();
    const embeddedPhotoErrors = new Map<number, string>();

    if (columns.profile_photo !== undefined) {
      for (const image of worksheet.getImages()) {
        const rowNumber = Math.floor(image.range.tl.nativeRow) + 1;
        const columnNumber = Math.floor(image.range.tl.nativeCol) + 1;
        if (columnNumber !== columns.profile_photo) continue;

        const imageData = workbook.getImage(Number(image.imageId));
        const extension = imageData.extension.toLowerCase();
        const mimeType = extension === 'jpeg' ? 'image/jpeg' : extension === 'png' ? 'image/png' : null;
        if (!mimeType) {
          embeddedPhotoErrors.set(rowNumber, 'Inserted profile photos must be JPEG or PNG images.');
          continue;
        }

        const imageBuffer = imageData.buffer
          ? Buffer.from(imageData.buffer)
          : Buffer.from((imageData.base64 || '').replace(/^data:image\/[^;]+;base64,/, ''), 'base64');
        if (!imageBuffer.length) {
          embeddedPhotoErrors.set(rowNumber, 'Could not read the inserted profile image.');
          continue;
        }
        if (imageBuffer.length >= 100 * 1024) {
          embeddedPhotoErrors.set(rowNumber, 'Inserted profile image must be smaller than 100 KB.');
          continue;
        }
        if (embeddedPhotos.has(rowNumber)) {
          embeddedPhotos.delete(rowNumber);
          embeddedPhotoErrors.set(rowNumber, 'Insert only one profile image per employee.');
          continue;
        }
        embeddedPhotos.set(rowNumber, `data:${mimeType};base64,${imageBuffer.toString('base64')}`);
      }
    }

    for (let rowNumber = 2; rowNumber <= worksheet.rowCount; rowNumber += 1) {
      const row = worksheet.getRow(rowNumber);
      const read = (field: string) => columns[field] ? row.getCell(columns[field]!).value : undefined;
      const fullName = cellText(read('full_name'));
      const email = cellText(read('email')).toLowerCase();
      const phone = cellText(read('phone')).replace(/\s+/g, '');
      const agencyName = cellText(read('agency_name'));
      const agencyNumber = cellText(read('agency_number'));
      const agencyIdValue = cellText(read('agency_id'));
      const dateOfJoining = cellDate(read('date_of_joining'));
      const photoCellValue = cellText(read('profile_photo'));
      const embeddedPhoto = embeddedPhotos.get(rowNumber);
      const profilePhoto = photoCellValue || embeddedPhoto;

      if (![fullName, email, phone, agencyName, agencyIdValue, cellText(read('date_of_joining')), profilePhoto, embeddedPhotoErrors.get(rowNumber)].some(Boolean)) continue;
      if (embeddedPhotoErrors.has(rowNumber)) {
        errors.push({ row: rowNumber, message: embeddedPhotoErrors.get(rowNumber)! });
        continue;
      }
      if (photoCellValue && embeddedPhoto) {
        errors.push({ row: rowNumber, message: 'Use either a Profile Photo URL or an inserted image, not both.' });
        continue;
      }
      if (!fullName) { errors.push({ row: rowNumber, message: 'Full Name is required.' }); continue; }
      if (!/^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(email)) { errors.push({ row: rowNumber, message: 'Enter a valid email address.' }); continue; }
      if (seenEmails.has(email)) { errors.push({ row: rowNumber, message: 'This email appears more than once in the workbook.' }); continue; }
      if (!/^\d{10}$/.test(phone)) { errors.push({ row: rowNumber, message: 'Phone must contain exactly 10 digits.' }); continue; }
      if (!agencyName && !agencyIdValue) { errors.push({ row: rowNumber, message: 'Agency Name is required.' }); continue; }
      if (!dateOfJoining) { errors.push({ row: rowNumber, message: 'Date of Joining is invalid or missing.' }); continue; }
      const agencyId = agencyIdValue ? Number(agencyIdValue) : undefined;
      if (agencyIdValue && (!Number.isInteger(agencyId) || (agencyId as number) <= 0)) {
        errors.push({ row: rowNumber, message: 'Agency ID must be a positive whole number.' });
        continue;
      }
      seenEmails.add(email);

      try {
        const result = await this.createEmployee({
          full_name: fullName,
          email,
          phone,
          agency_name: agencyName || undefined,
          agency_number: agencyNumber || undefined,
          agency_id: agencyId,
          date_of_joining: dateOfJoining,
          profile_photo: profilePhoto,
        });
        created += 1;
        credentials.push({
          employee_name: result.employee.full_name,
          username: result.initial_credentials.username,
          default_password: result.initial_credentials.default_password,
        });
      } catch (error: any) {
        errors.push({ row: rowNumber, message: error.message || 'Could not create employee.' });
      }
    }

    return { created, credentials, errors };
  }

  async getAllEmployees() {
    return this.employeeRepo.find({
      where: { active: true },
      relations: { agency: true },
      order: { full_name: 'ASC' },
    });
  }

  async getEmployeeById(id: number) {
    const emp = await this.employeeRepo.findOne({
      where: { id },
      relations: { agency: true },
    });
    if (!emp) throw new NotFoundException('Employee not found');
    return emp;
  }

  async updateEmployee(id: number, data: Partial<Employee>) {
    const emp = await this.employeeRepo.findOne({ where: { id } });
    if (!emp) throw new NotFoundException('Employee not found');
    const includesProfilePhoto = Object.prototype.hasOwnProperty.call(data, 'profile_photo');
    const profilePhoto = includesProfilePhoto ? validateProfilePhoto(data.profile_photo) ?? null : undefined;
    Object.assign(emp, data);
    if (includesProfilePhoto) emp.profile_photo = profilePhoto ?? null;
    return this.employeeRepo.save(emp);
  }

  async deactivateEmployee(id: number) {
    const emp = await this.employeeRepo.findOne({ where: { id } });
    if (!emp) throw new NotFoundException('Employee not found');
    emp.active = false;
    await this.employeeRepo.save(emp);

    // Also deactivate the user account
    await this.userRepo.update({ employee_id: id }, { active: false });

    return { success: true, message: 'Employee deactivated' };
  }

  async searchEmployees(query: string) {
    return this.employeeRepo
      .createQueryBuilder('e')
      .leftJoinAndSelect('e.agency', 'a')
      .where('e.active = :active', { active: true })
      .andWhere(
        '(LOWER(e.full_name) LIKE :q OR LOWER(e.email) LIKE :q OR e.phone LIKE :q)',
        { q: `%${query.toLowerCase()}%` },
      )
      .orderBy('e.full_name', 'ASC')
      .getMany();
  }

  async getEmployeesByAgency(agencyId: number) {
    return this.employeeRepo.find({
      where: { agency_id: agencyId, active: true },
      relations: { agency: true },
      order: { full_name: 'ASC' },
    });
  }
}
