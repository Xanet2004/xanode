import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync, statfsSync } from 'node:fs';
import os from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const gibibytes = (bytes) => Math.round(Number(bytes) / 1024 ** 3 * 10) / 10;

export function diskSpace(directory) {
  try {
    const stats = statfsSync(directory, { bigint: true });
    return {
      totalGiB: gibibytes(stats.blocks * stats.bsize),
      freeGiB: gibibytes(stats.bavail * stats.bsize),
    };
  } catch {
    return null;
  }
}

export function parseWindowsAdapters(output) {
  try {
    const data = JSON.parse(output);
    return (Array.isArray(data) ? data : [data])
      .filter((name) => typeof name === 'string' && name.trim().length > 0)
      .map((name) => name.trim());
  } catch {
    return [];
  }
}

export function parsePciAdapters(output) {
  const adapters = [];
  for (const line of output.split(/\r?\n/)) {
    const fields = line.match(/^\S+\s+"([^"]+)"\s+"([^"]+)"\s+"([^"]+)"/);
    if (fields && /^(VGA compatible controller|3D controller|Display controller)$/i.test(fields[1])) {
      adapters.push(`${fields[2]} ${fields[3]}`);
    }
  }
  return adapters;
}

function linuxDrmAdapters() {
  try {
    const root = '/sys/class/drm';
    return readdirSync(root).filter((entry) => /^card\d+$/.test(entry)).flatMap((card) => {
      try {
        const device = join(root, card, 'device');
        const vendor = readFileSync(join(device, 'vendor'), 'utf8').trim();
        const product = readFileSync(join(device, 'device'), 'utf8').trim();
        return /^0x[\da-f]{4}$/i.test(vendor) && /^0x[\da-f]{4}$/i.test(product)
          ? [`PCI display adapter ${vendor}:${product}`] : [];
      } catch {
        return [];
      }
    });
  } catch {
    return [];
  }
}

export function detectAdapters(platform = os.platform()) {
  const options = { encoding: 'utf8', timeout: 8000, windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'] };
  if (platform === 'win32') {
    try {
      return parseWindowsAdapters(execFileSync('powershell.exe', [
        '-NoLogo', '-NoProfile', '-NonInteractive', '-Command',
        'Get-CimInstance -ClassName Win32_VideoController | Select-Object -ExpandProperty Name | ConvertTo-Json -Compress',
      ], options));
    } catch {
      return [];
    }
  }
  if (platform === 'linux') {
    try {
      const adapters = parsePciAdapters(execFileSync('lspci', ['-mm'], {
        ...options, env: { ...process.env, LC_ALL: 'C' },
      }));
      if (adapters.length) return adapters;
    } catch {
      // PCI utilities are optional; try the kernel's display-device inventory.
    }
    return linuxDrmAdapters();
  }
  return [];
}

export function collectPreflight(directory = process.cwd()) {
  const adapters = detectAdapters();
  return {
    os: { platform: os.platform(), release: os.release(), architecture: os.arch() },
    ram: { totalGiB: gibibytes(os.totalmem()), freeGiB: gibibytes(os.freemem()) },
    disk: diskSpace(directory),
    gpu: { status: adapters.length ? 'detected' : 'not detected or unavailable', adapters },
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.stdout.write(`${JSON.stringify(collectPreflight(), null, 2)}\n`);
}
