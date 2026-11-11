import test from 'node:test';
import assert from 'node:assert/strict';
import {
  validateEmployeeEmail,
  validateEmployeePhone,
} from '../src/utils/employeeValidation.ts';
import {
  clearLastPage,
  getRecentLastPage,
  saveLastPage,
} from '../src/utils/lastPage.ts';
import {
  clearAuthSession,
  getStoredToken,
  getStoredUser,
  setAuthSession,
} from '../src/api/client.ts';

const createStorage = () => {
  const values = new Map();
  return {
    getItem: (key) => values.get(key) ?? null,
    setItem: (key, value) => values.set(key, String(value)),
    removeItem: (key) => values.delete(key),
  };
};

test('accepts standard email addresses and rejects malformed addresses', () => {
  assert.equal(validateEmployeeEmail('soham.bolla@example.com'), null);
  assert.match(validateEmployeeEmail('Sohamboll@gmail'), /valid email address/);
  assert.match(validateEmployeeEmail('name @example.com'), /valid email address/);
  assert.match(validateEmployeeEmail('first..last@example.com'), /valid email address/);
  assert.match(validateEmployeeEmail('name@example.c'), /valid email address/);
  assert.match(validateEmployeeEmail(''), /required/);
});

test('phone numbers must be exactly ten numeric digits', () => {
  assert.equal(validateEmployeePhone('5245262546'), null);
  assert.match(validateEmployeePhone('123456789'), /exactly 10 digits/);
  assert.match(validateEmployeePhone('12345678901'), /exactly 10 digits/);
  assert.match(validateEmployeePhone('12345a7890'), /exactly 10 digits/);
});

test('restores the exact saved page within five seconds and expires it after five seconds', () => {
  const storage = createStorage();
  const page = { role: 'ADMIN', tab: 'attendance' };
  saveLastPage(page, storage, 10000);

  assert.deepEqual(Object.keys(JSON.parse(storage.getItem('worksy_last_page'))).sort(), ['role', 'savedAt', 'tab']);
  assert.deepEqual(getRecentLastPage(storage, 15000), page);
  assert.equal(getRecentLastPage(storage, 15001), null);
  assert.equal(getRecentLastPage(storage, 15001), null);
});

test('restores an employee subtab and supports explicit logout cleanup', () => {
  const storage = createStorage();
  const page = { role: 'EMPLOYEE', tab: 'flags' };
  saveLastPage(page, storage, 5000);
  assert.deepEqual(getRecentLastPage(storage, 5001), page);
  clearLastPage(storage);
  assert.equal(getRecentLastPage(storage, 5001), null);

  const user = { id: 1, username: 'admin', role: 'ADMIN', must_change_password: false, employee_id: null };
  setAuthSession('ephemeral-token', user);
  assert.equal(getStoredToken(), 'ephemeral-token');
  assert.deepEqual(getStoredUser(), user);
  clearAuthSession();
  assert.equal(getStoredToken(), null);
  assert.equal(getStoredUser(), null);
});

test('a new app runtime starts without a prior in-memory authentication session', async () => {
  setAuthSession('old-runtime-token', {
    id: 1,
    username: 'admin',
    role: 'ADMIN',
    must_change_password: false,
    employee_id: null,
  });

  const clearedLegacyKeys = [];
  globalThis.localStorage = {
    removeItem: (key) => clearedLegacyKeys.push(key),
  };
  const restartedClient = await import(`../src/api/client.ts?runtime=${Date.now()}`);
  assert.equal(restartedClient.getStoredToken(), null);
  assert.equal(restartedClient.getStoredUser(), null);
  assert.deepEqual(clearedLegacyKeys.sort(), ['worksy_token', 'worksy_user']);
  delete globalThis.localStorage;
  clearAuthSession();
});
