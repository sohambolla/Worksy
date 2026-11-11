import { validate } from 'class-validator';
import * as ExcelJS from 'exceljs';
import { CreateEmployeeDto } from './dto/employee.dto';
import { EmployeeService } from './employee.service';

describe('employee create validation', () => {
  const validEmployee = {
    full_name: 'Soham Bolla',
    email: 'soham.bolla@example.com',
    phone: '5245262546',
    agency_name: 'Genie',
    agency_number: '1234',
    date_of_joining: '2026-10-17',
    profile_photo: 'https://example.com/soham.jpg',
  };

  const validateInput = (input: Record<string, unknown>) =>
    validate(Object.assign(new CreateEmployeeDto(), input));

  it('accepts a valid email and ten digit phone number', async () => {
    expect(await validateInput(validEmployee)).toHaveLength(0);
  });

  it('rejects malformed email addresses', async () => {
    const errors = await validateInput({ ...validEmployee, email: 'Sohamboll@gmail' });
    expect(errors.map((error) => error.property)).toContain('email');
    expect(errors.find((error) => error.property === 'email')?.constraints).toMatchObject({
      isEmail: 'email must be a valid email address',
    });
  });

  it.each(['123456789', '12345678901', '12345a7890'])(
    'rejects phone value %s',
    async (phone) => {
      const errors = await validateInput({ ...validEmployee, phone });
      expect(errors.map((error) => error.property)).toContain('phone');
    },
  );
});

describe('EmployeeService.createEmployee', () => {
  it('creates a new agency with the employee in one transaction and returns the installed client response shape', async () => {
    const savedAgency = { id: 7, name: 'Genie', agency_number: '1234', active: true };
    const agencyQueryBuilder = {
      where: jest.fn().mockReturnThis(),
      getOne: jest.fn().mockResolvedValue(null),
    };
    const agencyRepo = {
      createQueryBuilder: jest.fn(() => agencyQueryBuilder),
      findOne: jest.fn().mockResolvedValue(savedAgency),
      create: jest.fn((input) => input),
      save: jest.fn(async (input) => ({ id: 7, ...input })),
    };
    const manager = {
      getRepository: jest.fn(() => agencyRepo),
      create: jest.fn((_entity, input) => input),
      save: jest.fn(async (input) => input.full_name
        ? { id: 12, ...input }
        : { id: 13, ...input }),
    };
    const dataSource = {
      transaction: jest.fn((callback) => callback(manager)),
    };
    const employeeQueryBuilder = {
      where: jest.fn().mockReturnThis(),
      getOne: jest.fn().mockResolvedValue(null),
    };
    const employeeRepo = { createQueryBuilder: jest.fn(() => employeeQueryBuilder) };
    const userRepo = { findOne: jest.fn().mockResolvedValue(null) };
    const service = new EmployeeService(employeeRepo as any, userRepo as any, dataSource as any);

    const response = await service.createEmployee({
      full_name: 'Soham Bolla',
      email: 'soham.bolla@example.com',
      phone: '5245262546',
      agency_name: ' Genie ',
      agency_number: '1234',
      date_of_joining: '2026-10-17',
      profile_photo: 'https://example.com/soham.jpg',
    });

    expect(dataSource.transaction).toHaveBeenCalledTimes(1);
    expect(employeeQueryBuilder.where).toHaveBeenCalledWith(
      'LOWER(employee.email) = :email',
      { email: 'soham.bolla@example.com' },
    );
    expect(agencyQueryBuilder.where).toHaveBeenCalledWith(
      'LOWER(agency.name) = :name',
      { name: 'genie' },
    );
    expect(agencyRepo.create).toHaveBeenCalledWith({ name: 'Genie', agency_number: '1234' });
    expect(response.employee).toMatchObject({
      id: 12,
      full_name: 'Soham Bolla',
      agency_id: 7,
      profile_photo: 'https://example.com/soham.jpg',
    });
    expect(response.initial_credentials).toEqual({
      username: 'sohambolla',
      default_password: '5245262546',
    });
  });
});

describe('EmployeeService employee import photos', () => {
  it('includes profile-photo instructions in the downloadable employee template', async () => {
    const service = Object.create(EmployeeService.prototype) as EmployeeService;
    const buffer = await service.createEmployeeImportTemplate();
    const workbook = new ExcelJS.Workbook();
    await workbook.xlsx.load(buffer as unknown as Parameters<typeof workbook.xlsx.load>[0]);

    expect(workbook.getWorksheet('Employees')?.getRow(1).values).toContain(
      'Profile Photo URL or Inserted Image (Optional)',
    );
    expect(workbook.getWorksheet('Instructions')?.getSheetValues().flat()).toContain(
      'In the photo column, enter a direct HTTPS image URL to an image under 100 KB OR insert one JPEG/PNG image anchored inside that employee row. Do not use both.',
    );
  });

  it('passes an optional profile-photo URL from the workbook into the employee record', async () => {
    const workbook = new ExcelJS.Workbook();
    const worksheet = workbook.addWorksheet('Employees');
    worksheet.addRow(['Full Name', 'Email', 'Phone', 'Agency Name', 'Date of Joining', 'Profile Photo URL or Inserted Image (Optional)']);
    worksheet.addRow([
      'Soham Bolla',
      'soham.bolla@example.com',
      '5245262546',
      'Genie',
      '2026-10-17',
      'https://example.com/soham.jpg',
    ]);
    const buffer = Buffer.from(await workbook.xlsx.writeBuffer());
    const service = Object.create(EmployeeService.prototype) as EmployeeService;
    const createEmployee = jest.spyOn(service, 'createEmployee').mockResolvedValue({
      employee: { full_name: 'Soham Bolla' },
      initial_credentials: { username: 'sohambolla', default_password: '5245262546' },
    } as any);

    const result = await service.importEmployeesFromExcel(buffer);

    expect(result.created).toBe(1);
    expect(createEmployee).toHaveBeenCalledWith(expect.objectContaining({
      profile_photo: 'https://example.com/soham.jpg',
    }));
  });

  it('imports a JPEG or PNG image inserted in the employee photo column when it is below 100 KB', async () => {
    const workbook = new ExcelJS.Workbook();
    const worksheet = workbook.addWorksheet('Employees');
    worksheet.addRow(['Full Name', 'Email', 'Phone', 'Agency Name', 'Date of Joining', 'Profile Photo URL or Inserted Image (Optional)']);
    worksheet.addRow(['Soham Bolla', 'soham.bolla@example.com', '5245262546', 'Genie', '2026-10-17', '']);
    const imageBytes = Buffer.from(
      'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/bT8AAAAASUVORK5CYII=',
      'base64',
    );
    const imageId = workbook.addImage({ buffer: imageBytes, extension: 'png' });
    worksheet.addImage(imageId, { tl: { col: 5, row: 1 }, br: { col: 6, row: 2 } });
    const buffer = Buffer.from(await workbook.xlsx.writeBuffer());
    const service = Object.create(EmployeeService.prototype) as EmployeeService;
    const createEmployee = jest.spyOn(service, 'createEmployee').mockResolvedValue({
      employee: { full_name: 'Soham Bolla' },
      initial_credentials: { username: 'sohambolla', default_password: '5245262546' },
    } as any);

    const result = await service.importEmployeesFromExcel(buffer);

    expect(result.created).toBe(1);
    expect(createEmployee).toHaveBeenCalledWith(expect.objectContaining({
      profile_photo: `data:image/png;base64,${imageBytes.toString('base64')}`,
    }));
  });

  it('skips an Excel row when an inserted profile image is 100 KB or larger', async () => {
    const workbook = new ExcelJS.Workbook();
    const worksheet = workbook.addWorksheet('Employees');
    worksheet.addRow(['Full Name', 'Email', 'Phone', 'Agency Name', 'Date of Joining', 'Profile Photo URL or Inserted Image (Optional)']);
    worksheet.addRow(['Soham Bolla', 'soham.bolla@example.com', '5245262546', 'Genie', '2026-10-17', '']);
    const imageId = workbook.addImage({ buffer: Buffer.alloc(100 * 1024), extension: 'png' });
    worksheet.addImage(imageId, { tl: { col: 5, row: 1 }, br: { col: 6, row: 2 } });
    const buffer = Buffer.from(await workbook.xlsx.writeBuffer());
    const service = Object.create(EmployeeService.prototype) as EmployeeService;
    const createEmployee = jest.spyOn(service, 'createEmployee');

    const result = await service.importEmployeesFromExcel(buffer);

    expect(result.created).toBe(0);
    expect(result.errors).toContainEqual({ row: 2, message: 'Inserted profile image must be smaller than 100 KB.' });
    expect(createEmployee).not.toHaveBeenCalled();
  });
});
