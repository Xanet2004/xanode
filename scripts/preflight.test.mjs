import { test } from 'node:test';
import assert from 'node:assert/strict';
import { join } from 'node:path';
import { collectPreflight, detectAdapters, diskSpace, parsePciAdapters, parseWindowsAdapters } from './preflight.mjs';

test('Windows GPU inventory accepts single and multiple generic adapters', () => {
  assert.deepEqual(parseWindowsAdapters('"Example Integrated Graphics"'), ['Example Integrated Graphics']);
  assert.deepEqual(parseWindowsAdapters('[" Example Graphics ","Virtual Display"]'), ['Example Graphics', 'Virtual Display']);
  assert.deepEqual(parseWindowsAdapters(''), []);
  assert.deepEqual(parseWindowsAdapters('null'), []);
});

test('Linux PCI inventory selects display controllers from any vendor', () => {
  const inventory = [
    '00:02.0 "VGA compatible controller" "Example Vendor" "Integrated Graphics"',
    '01:00.0 "3D controller" "Other Vendor" "Discrete Graphics"',
    '02:00.0 "Display controller" "Virtual Vendor" "Virtual GPU"',
    '03:00.0 "Ethernet controller" "Example Vendor" "Ethernet"',
  ].join('\n');
  assert.deepEqual(parsePciAdapters(inventory), [
    'Example Vendor Integrated Graphics', 'Other Vendor Discrete Graphics', 'Virtual Vendor Virtual GPU',
  ]);
  assert.deepEqual(parsePciAdapters(''), []);
});

test('missing disk or unsupported GPU probe degrades safely', () => {
  assert.equal(diskSpace(join(process.cwd(), 'synthetic-absent-resource-directory')), null);
  assert.deepEqual(detectAdapters('unsupported-platform'), []);
});

test('local report has only OS, aggregate resources and GPU adapter names', () => {
  const report = collectPreflight();
  assert.deepEqual(Object.keys(report), ['os', 'ram', 'disk', 'gpu']);
  assert.ok(report.os.platform);
  assert.ok(report.os.release);
  assert.ok(report.os.architecture);
  assert.ok(report.ram.totalGiB > 0);
  assert.ok(report.ram.freeGiB >= 0 && report.ram.freeGiB <= report.ram.totalGiB);
  assert.ok(report.disk === null || (report.disk.totalGiB > 0 && report.disk.freeGiB >= 0));
  assert.ok(Array.isArray(report.gpu.adapters));
});
