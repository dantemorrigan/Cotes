(() => {
  const open = document.querySelector('#gallery-open');
  const gallery = document.createElement('dialog');
  gallery.className = 'shots';
  gallery.innerHTML = `
    <div class="shots-platforms" role="group">
      <button data-platform="android">Android</button>
      <button data-platform="windows">Windows</button>
    </div>
    <button class="shots-close" autofocus>
      <svg width="20" height="20" viewBox="0 0 20 20" aria-hidden="true">
        <path d="m4 4 12 12M4 16 16 4"/>
      </svg>
    </button>
    <div class="shots-stage">
      <button class="shots-prev">
        <svg width="20" height="20" viewBox="0 0 20 20" aria-hidden="true">
          <path d="m12.5 4-6 6 6 6"/>
        </svg>
      </button>
      <img draggable="false" alt="">
      <button class="shots-next">
        <svg width="20" height="20" viewBox="0 0 20 20" aria-hidden="true">
          <path d="m7.5 4 6 6-6 6"/>
        </svg>
      </button>
    </div>
    <div class="shots-caption" aria-live="polite" aria-atomic="true"></div>`;
  document.body.append(gallery);
  open.setAttribute('aria-haspopup', 'dialog');

  const platforms = gallery.querySelector('.shots-platforms');
  const close = gallery.querySelector('.shots-close');
  const stage = gallery.querySelector('.shots-stage');
  const photo = stage.querySelector('img');
  const previous = stage.querySelector('.shots-prev');
  const next = stage.querySelector('.shots-next');
  const caption = gallery.querySelector('.shots-caption');
  let slides, index, touch;

  function show(number) {
    index = (number + slides.length) % slides.length;
    const [file, label] = slides[index];
    photo.src = 'screenshots/' + file;
    photo.alt = label;
    caption.textContent = label;
    const counter = document.createElement('span');
    counter.textContent = `${index + 1} / ${slides.length}`;
    caption.append(counter);
  }

  function choose(platform) {
    const ru = document.documentElement.lang === 'ru';
    for (const button of platforms.children) {
      button.setAttribute('aria-pressed', button.dataset.platform === platform);
    }
    gallery.dataset.platform = platform;
    if (platform === 'windows') {
      slides = [
        ['windows-light.png', ru ? 'Светлая тема' : 'Light theme · Russian UI'],
        ['windows-dark.png', ru ? 'Тёмная тема' : 'Dark theme · Russian UI'],
      ];
    } else {
      slides = ru ? [
        ['android-light-list.png', 'Список заметок'],
        ['android-light-editor-existing.png', 'Редактор'],
        ['android-dark-search.png', 'Поиск по заметкам'],
        ['android-dark-pinned.png', 'Закреплённые заметки'],
      ] : [
        ['android-light-list-en.webp', 'All notes'],
        ['android-light-editor-en.webp', 'Note editor'],
        ['android-light-search-en.webp', 'Search results'],
        ['android-dark-list-en.webp', 'Dark theme'],
      ];
    }
    show(0);
  }

  open.addEventListener('click', () => {
    const ru = document.documentElement.lang === 'ru';
    gallery.setAttribute('aria-label', ru ? 'Скриншоты Cotes' : 'Cotes screenshots');
    platforms.setAttribute('aria-label', ru ? 'Платформа' : 'Platform');
    close.setAttribute('aria-label', ru ? 'Закрыть' : 'Close');
    previous.setAttribute('aria-label', ru ? 'Предыдущий скриншот' : 'Previous screenshot');
    next.setAttribute('aria-label', ru ? 'Следующий скриншот' : 'Next screenshot');
    choose('android');
    gallery.showModal();
  });

  for (const button of platforms.children) {
    button.onclick = () => choose(button.dataset.platform);
  }
  close.onclick = () => gallery.close();
  previous.onclick = () => show(index - 1);
  next.onclick = () => show(index + 1);
  gallery.onclick = event => {
    if (event.target === gallery || event.target === stage) gallery.close();
  };
  gallery.onkeydown = event => {
    if (event.key === 'ArrowLeft') show(index - 1);
    if (event.key === 'ArrowRight') show(index + 1);
  };
  stage.ontouchstart = event => {
    touch = event.touches.length === 1 ? event.touches[0] : null;
  };
  stage.ontouchend = event => {
    if (!touch) return;
    const dx = event.changedTouches[0].clientX - touch.clientX;
    const dy = event.changedTouches[0].clientY - touch.clientY;
    if (Math.abs(dx) > Math.max(40, Math.abs(dy))) show(index + (dx > 0 ? -1 : 1));
    touch = null;
  };
  photo.onload = () => {
    if (!matchMedia('(prefers-reduced-motion: reduce)').matches) {
      photo.animate([{opacity: 0.3, transform: 'translateY(6px)'}, {}], {duration: 200, easing: 'ease-out'});
    }
  };
})();
