// @vitest-environment happy-dom
import { expect, it } from 'vitest';
import { applyPhotoSize, loadPhotoSize, PHOTO_SIZE_MAX, PHOTO_SIZE_MIN } from './photoSize';

it('keeps the chosen size within its limits and puts it on the page', () => {
  localStorage.clear();
  expect(loadPhotoSize()).toBe(1);
  expect(applyPhotoSize(1.2)).toBe(1.2);
  expect(loadPhotoSize()).toBe(1.2);
  expect(document.documentElement.style.getPropertyValue('--photo-scale')).toBe('1.2');
  expect(applyPhotoSize(9)).toBe(PHOTO_SIZE_MAX);
  localStorage.setItem('pm.photoSize', '0.1');
  expect(loadPhotoSize()).toBe(PHOTO_SIZE_MIN);
  localStorage.setItem('pm.photoSize', 'large');
  expect(loadPhotoSize()).toBe(1);
});
