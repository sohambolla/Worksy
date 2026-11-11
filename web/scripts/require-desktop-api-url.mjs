import { readFileSync } from 'node:fs';

const readProductionApiUrl = () => {
  try {
    const productionEnv = readFileSync('.env.production', 'utf8');
    const assignment = productionEnv.match(/^\s*(?:export\s+)?VITE_API_BASE_URL\s*=\s*(.*?)\s*$/m);
    const value = assignment?.[1]?.trim();
    if (!value) return undefined;
    return value.replace(/^(['"])(.*)\1$/, '$2');
  } catch {
    return undefined;
  }
};

const value = process.env.VITE_API_BASE_URL?.trim() || readProductionApiUrl();

if (!value) {
  console.error('Set VITE_API_BASE_URL to the deployed HTTPS Worksy API before building the desktop installer.');
  process.exit(1);
}

let apiUrl;
try {
  apiUrl = new URL(value);
} catch {
  console.error('VITE_API_BASE_URL must be a valid HTTPS URL.');
  process.exit(1);
}

if (
  apiUrl.protocol !== 'https:'
  || apiUrl.username
  || apiUrl.password
  || apiUrl.search
  || apiUrl.hash
  || /example\.(com|net|org)|your-|placeholder/i.test(apiUrl.hostname)
) {
  console.error('VITE_API_BASE_URL must be a real HTTPS API URL without credentials, query parameters, or placeholders.');
  process.exit(1);
}
