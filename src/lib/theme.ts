export type ThemeSetting = 'light' | 'dark' | 'system';
export type Theme = 'light' | 'dark';

const KEY = 'pm.theme';

export function resolveTheme(setting: ThemeSetting, systemPrefersDark: boolean): Theme {
  if (setting === 'system') return systemPrefersDark ? 'dark' : 'light';
  return setting;
}

export function loadThemeSetting(): ThemeSetting {
  const saved = localStorage.getItem(KEY);
  return saved === 'light' || saved === 'dark' ? saved : 'system';
}

/** Applies the setting now and follows OS changes while it is System. Returns a cleanup. */
export function applyTheme(setting: ThemeSetting): () => void {
  localStorage.setItem(KEY, setting);
  const query = window.matchMedia('(prefers-color-scheme: dark)');
  const apply = () => {
    document.documentElement.dataset.theme = resolveTheme(setting, query.matches);
  };
  apply();
  query.addEventListener('change', apply);
  return () => query.removeEventListener('change', apply);
}
