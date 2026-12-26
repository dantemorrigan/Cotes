const copy = {
  ru: {
    soon: 'Скоро',
    title: 'Cotes — заметки для Android и Windows',
    gallery: 'Скриншоты', language: 'Выбрать язык',
    first: 'Открыл — и ', last: 'пишешь.',
    description: 'Личные заметки с автосохранением. Работают офлайн и по желанию синхронизируются через Google Drive.',
    download: 'Скачать для ', releases: 'Все версии', privacy: 'Конфиденциальность',
    pet: 'Погладь меня', meow: 'Погладить кота и услышать мяуканье',
    pause: 'Остановить анимацию', play: 'Включить анимацию',
    android: 'Android 8.0 и новее. Откройте скачанный APK на телефоне или планшете, чтобы установить Cotes.',
    windows: 'Предварительная версия для Windows 10 и 11 x64. Запустите установщик EXE. Права администратора не нужны. Установщик пока без цифровой подписи.',
    portableDownload: 'Скачать Cotes для Windows ', portableLabel: 'Без установки · ZIP',
    portable: 'Предварительная версия для Windows 10 и 11 x64. Распакуйте весь ZIP, затем запустите Cotes.exe.',
    close: 'Закрыть', silent: 'Не удалось воспроизвести звук.'
  },
  en: {
    soon: 'Coming soon',
    title: 'Cotes — Notes for Android and Windows',
    gallery: 'Screenshots', language: 'Select language',
    first: 'Open and ', last: 'write.',
    description: 'Private notes that save as you type. Write offline or sync across devices with your own Google Drive.',
    download: 'Download for ', releases: 'All releases', privacy: 'Privacy policy',
    pet: 'Pet me', meow: 'Pet the cat to hear a meow',
    pause: 'Pause animations', play: 'Play animations',
    android: 'For Android 8.0 and later. Open the downloaded APK on your phone or tablet to install Cotes.',
    windows: 'Preview for Windows 10 and 11 x64. Run the EXE to install Cotes for your account. No administrator rights required. The installer is unsigned.',
    portableDownload: 'Download Cotes for Windows ', portableLabel: 'Portable ZIP',
    portable: 'Preview for Windows 10 and 11 x64. Extract the entire ZIP before running Cotes.exe.',
    close: 'Close', silent: 'Unable to play the sound.'
  }
};

const root = document.documentElement;
const menu = document.querySelector('#languages');
const switcher = document.querySelector('#switcher');
const motion = document.querySelector('.motion');
const galleryButton = document.querySelector('#gallery-open');
const pet = document.querySelector('.pet');
const audio = document.querySelector('#meow');
const notice = document.querySelector('.notice');
const dismiss = notice.querySelector('button');

function preference(key, value) {
  try {
    if (value === undefined) return localStorage.getItem(key);
    localStorage.setItem(key, value);
  } catch { /* The page also works with storage disabled. */ }
}

function label(element, text) {
  element.setAttribute('aria-label', text);
  element.title = text;
}

let t;
function setMotion(paused) {
  root.classList.toggle('still', paused);
  label(motion, paused ? t.play : t.pause);
}

function setLanguage(lang) {
  root.lang = lang;
  t = copy[lang];
  document.title = t.title;
  document.querySelector('meta[name="description"]').content = t.description;
  document.querySelectorAll('[data-t]').forEach(el => el.textContent = t[el.dataset.t]);
  for (const link of document.querySelectorAll('.downloads a:not(.rustore)')) link.title = t[link.className];
  switcher.querySelector('span').textContent = lang.toUpperCase();
  for (const link of menu.children) link.setAttribute('aria-current', link.lang === lang);
  document.querySelector('.brand').href = '?lang=' + lang;
  label(switcher, t.language);
  label(galleryButton, t.gallery);
  label(pet, t.meow);
  label(dismiss, t.close);
  setMotion(preference('cotes-motion') === 'paused');
  notice.hidden = true;
}

function initialLanguage() {
  const requested = new URLSearchParams(location.search).get('lang');
  const locales = [requested, navigator.language, ...(navigator.languages || [])];
  for (const locale of locales) {
    const lang = locale?.toLowerCase().split('-')[0];
    if (Object.hasOwn(copy, lang)) return lang;
  }
  return 'en';
}

setLanguage(initialLanguage());

function toggleMenu(show) {
  menu.hidden = !show;
  switcher.setAttribute('aria-expanded', String(show));
}
switcher.onclick = () => toggleMenu(menu.hidden);
for (const link of menu.children) {
  link.onclick = event => {
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    setLanguage(link.lang);
    toggleMenu(false);
    switcher.focus();
    history.replaceState(null, '', link.href);
  };
}
document.addEventListener('click', event => {
  if (!event.target.closest('.language')) toggleMenu(false);
});
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && !menu.hidden) {
    toggleMenu(false);
    switcher.focus();
  }
});
document.querySelector('.language').addEventListener('focusout', event => {
  if (!event.currentTarget.contains(event.relatedTarget)) toggleMenu(false);
});

motion.onclick = () => {
  const paused = !root.classList.contains('still');
  setMotion(paused);
  preference('cotes-motion', paused ? 'paused' : 'playing');
};

let timeout;
function message(text) {
  clearTimeout(timeout);
  notice.hidden = false;
  notice.querySelector('span').textContent = text;
  timeout = setTimeout(() => notice.hidden = true, 9000);
}
dismiss.onclick = () => notice.hidden = true;
for (const link of document.querySelectorAll('.downloads a:not(.rustore)')) {
  link.onclick = () => message(t[link.className]);
}

pet.onclick = () => {
  if (pet.classList.contains('loved')) return;
  pet.classList.add('loved');
  setTimeout(() => pet.classList.remove('loved'), 1500);
  audio.volume = .48;
  audio.currentTime = 0;
  audio.play().catch(() => message(t.silent));
};

// Let the stars and paper plane follow the pointer at different depths.
const parallax = matchMedia('(pointer: fine) and (prefers-reduced-motion: no-preference)');
const stars = document.querySelector('.stars');
const flight = document.querySelector('.flight');
document.addEventListener('pointermove', event => {
  if (!parallax.matches || root.classList.contains('still') || document.querySelector('.shots[open]')) return;
  const x = event.clientX / innerWidth - .5;
  const y = event.clientY / innerHeight - .5;
  stars.style.translate = `${-10 * x}px ${-10 * y}px`;
  flight.style.translate = `${24 * x}px ${24 * y}px`;
});
