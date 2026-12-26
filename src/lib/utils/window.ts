// Size of the resizable secondary windows, remembered between openings.

const key = (label: string) => `window-size-${label}`;

/** Size to open a window with: the remembered one or the default, fitted to the screen. */
export function initialSize(label: string, width: number, height: number) {
  try {
    const saved = JSON.parse(localStorage.getItem(key(label)) ?? 'null');
    if (saved?.width > 0 && saved?.height > 0) ({ width, height } = saved);
  } catch {
    // Unreadable value: use the default.
  }
  return {
    width: Math.min(width, screen.availWidth),
    height: Math.min(height, screen.availHeight - 20),
  };
}

/** Remember the size of the current window. Returns a cleanup function. */
export function rememberSize(label: string): () => void {
  let timer: ReturnType<typeof setTimeout>;
  function onResize() {
    clearTimeout(timer);
    timer = setTimeout(() => {
      const size = { width: window.innerWidth, height: window.innerHeight };
      // Do not store the size of a maximized window.
      if (size.width >= screen.availWidth && size.height >= screen.availHeight) return;
      localStorage.setItem(key(label), JSON.stringify(size));
    }, 200);
  }
  window.addEventListener('resize', onResize);
  return () => {
    clearTimeout(timer);
    window.removeEventListener('resize', onResize);
  };
}
