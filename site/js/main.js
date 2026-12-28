// The landing page: theme, smooth scrolling and the scenes. See the README for how to preview it.
import { calm, setTuiTheme } from './tui.js';
import { run } from './run.js';
import { sections } from './sections.js';
import { glue } from './parts.js';
import './footer.js';

const root = document.documentElement;
const system = matchMedia('(prefers-color-scheme: dark)');
const theme = () => { setTuiTheme(root.dataset.theme === 'dark'); };
document.querySelector('.theme').addEventListener('click', () => {
  root.dataset.theme = root.dataset.theme === 'dark' ? 'light' : 'dark';
  try { localStorage.theme = root.dataset.theme; } catch { /* private window: the choice lasts for this visit */ }
  theme();
});
system.addEventListener('change', () => { if (!localStorage.theme) { root.dataset.theme = system.matches ? 'dark' : 'light'; theme(); } });
theme();

// Lenis eases the wheel on GSAP's clock, so scrolling and animation share one frame.
const lenis = calm ? null : new Lenis({ allowNestedScroll: true });
if (lenis) {
  gsap.ticker.add((time) => lenis.raf(time * 1000));
  gsap.ticker.lagSmoothing(0);
}
document.addEventListener('click', (e) => {
  const link = e.target.closest?.('a[href^="#"]');
  if (!link || e.defaultPrevented || e.button || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
  const target = link.hash === '#top' ? 0 : document.querySelector(link.hash);
  if (target === null) return;
  e.preventDefault();
  history.pushState(null, '', link.hash);
  if (lenis) lenis.scrollTo(target, { duration: 1.4, easing: (t) => 1 - (1 - t) ** 4 });
  else if (target) target.scrollIntoView();
  else scrollTo(0, 0);
});

// Loops off screen stand still.
const off = new IntersectionObserver((list) => { for (const { target, isIntersecting } of list) target.classList.toggle('off', !isIntersecting); }, { rootMargin: '20%' });
for (const el of document.querySelectorAll('main > section')) off.observe(el);

document.querySelectorAll('.t-display, .t-body, .faq details p').forEach(glue);
run(lenis);
sections();
