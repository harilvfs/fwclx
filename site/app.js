(() => {
  'use strict';

  const THEMES = [
    ['catppuccin-mocha', 'Catppuccin Mocha', { bg: '#1e1e2e', fg: '#cdd6f4', primary: '#89b4fa', secondary: '#add8be', accent: '#f38ba8' }],
    ['dracula', 'Dracula', { bg: '#282a36', fg: '#f8f8f2', primary: '#bd93f9', secondary: '#8be9fd', accent: '#ff79c6' }],
    ['everforest', 'Everforest', { bg: '#2d353b', fg: '#d3c6aa', primary: '#a7c080', secondary: '#7fbbb3', accent: '#d699b6' }],
    ['gruvbox', 'Gruvbox', { bg: '#282828', fg: '#ebdbb2', primary: '#fabd2f', secondary: '#b8bb26', accent: '#d3869b' }],
    ['light', 'Light', { bg: '#f6f6f4', fg: '#1b1b1f', primary: '#3f5b9e', secondary: '#5e6e7e', accent: '#7c5290' }],
    ['nord', 'Nord', { bg: '#2e3440', fg: '#eceff4', primary: '#88c0d0', secondary: '#8fbebb', accent: '#b48ead' }],
    ['plain-dark', 'Plain dark', { bg: '#000000', fg: '#e6e6e6', primary: '#aaaaaa', secondary: '#888888', accent: '#c8c8c8' }],
    ['rose-pine', 'Rose Pine', { bg: '#191724', fg: '#e0def4', primary: '#c4a7e7', secondary: '#9ccfd8', accent: '#ebbcba' }],
    ['warm-reading', 'Warm reading', { bg: '#f3e9d6', fg: '#4a3a2a', primary: '#9c5a32', secondary: '#83705a', accent: '#8e546a' }],
  ];

  const root = document.documentElement;
  const $ = (id) => document.getElementById(id);
  let toastTimer = 0;

  function makeSvgUse(id, className) {
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('class', className);
    svg.setAttribute('aria-hidden', 'true');
    const use = document.createElementNS('http://www.w3.org/2000/svg', 'use');
    use.setAttribute('href', `#${id}`);
    svg.append(use);
    return svg;
  }

  function buildThemeOption(id, label, colors) {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'theme-option';
    button.dataset.theme = id;
    button.setAttribute('aria-pressed', String(root.dataset.theme === id));
    button.style.setProperty('--sw-bg', colors.bg);
    button.style.setProperty('--sw-fg', colors.fg);
    button.style.setProperty('--sw-primary', colors.primary);
    button.style.setProperty('--sw-secondary', colors.secondary);
    button.style.setProperty('--sw-accent', colors.accent);

    const preview = document.createElement('span');
    preview.className = 'theme-preview';
    preview.setAttribute('aria-hidden', 'true');

    const bar = document.createElement('span');
    bar.className = 'theme-preview-bar';
    const line = document.createElement('span');
    line.className = 'theme-preview-line';
    const shortLine = document.createElement('span');
    shortLine.className = 'theme-preview-line short';
    const tag = document.createElement('span');
    tag.className = 'theme-preview-tag';
    preview.append(bar, line, shortLine, tag);

    const meta = document.createElement('span');
    meta.className = 'theme-meta';
    const name = document.createElement('span');
    name.className = 'theme-name';
    name.textContent = label;
    meta.append(name, makeSvgUse('i-check', 'theme-check'));

    button.append(preview, meta);
    button.addEventListener('click', () => setTheme(id));
    return button;
  }

  function buildThemes() {
    const targets = [$('theme-grid'), $('theme-list')].filter(Boolean);
    targets.forEach((target) => {
      THEMES.forEach(([id, label, colors]) => {
        target.append(buildThemeOption(id, label, colors));
      });
    });
  }

  function setTheme(name, save = true) {
    if (!THEMES.some(([id]) => id === name)) return;
    root.dataset.theme = name;
    if (save) {
      try { localStorage.setItem('fwclx-web-theme', name); } catch {}
    }
    document.querySelectorAll('.theme-option').forEach((button) => {
      button.setAttribute('aria-pressed', String(button.dataset.theme === name));
    });
    const themeMeta = document.querySelector('meta[name="theme-color"]');
    if (themeMeta) {
      themeMeta.content = getComputedStyle(root).getPropertyValue('--bg').trim();
    }
  }

  function toast(message) {
    const el = $('toast');
    if (!el) return;
    el.textContent = message;
    el.classList.add('show');
    clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => el.classList.remove('show'), 2000);
  }

  function copyText(text) {
    if (navigator.clipboard && window.isSecureContext) {
      return navigator.clipboard.writeText(text);
    }
    return new Promise((resolve, reject) => {
      const area = document.createElement('textarea');
      area.value = text;
      area.setAttribute('readonly', '');
      area.style.cssText = 'position:fixed;left:-9999px;top:0';
      document.body.append(area);
      area.select();
      let ok = false;
      try { ok = document.execCommand('copy'); } catch {}
      area.remove();
      ok ? resolve() : reject(new Error('copy failed'));
    });
  }

  function setupCopy() {
    const markCopied = (button) => {
      const use = button.querySelector('use');
      if (!use) return;
      button.classList.add('copied');
      use.setAttribute('href', '#i-check');
      clearTimeout(button.copyTimer);
      button.copyTimer = window.setTimeout(() => {
        button.classList.remove('copied');
        use.setAttribute('href', '#i-copy');
      }, 1800);
    };
    document.addEventListener('click', (event) => {
      const button = event.target.closest('.copy-btn');
      if (!button) return;
      const code = button.closest('.cmdline, .mini-command')?.querySelector('code');
      if (!code) return;
      const lines = Array.from(code.querySelectorAll('.cmd-line'));
      const text = lines.length
        ? lines.map((line) => line.textContent.trim()).join('\n')
        : code.textContent.trim().replace(/^\$\s+/, '');
      copyText(text)
        .then(() => {
          markCopied(button);
          toast('Copied');
        })
        .catch(() => toast('Copy failed'));
    });
  }

  function setupMenu() {
    const nav = $('site-nav');
    const toggle = $('menu-toggle');
    if (!nav || !toggle) return;
    const close = () => {
      nav.classList.remove('open');
      toggle.setAttribute('aria-expanded', 'false');
    };
    toggle.addEventListener('click', () => {
      const open = nav.classList.toggle('open');
      toggle.setAttribute('aria-expanded', String(open));
    });
    nav.addEventListener('click', (event) => {
      if (event.target.closest('a')) close();
    });
    document.addEventListener('click', (event) => {
      if (!nav.classList.contains('open')) return;
      if (toggle.contains(event.target) || nav.contains(event.target)) return;
      close();
    });
    document.addEventListener('keydown', (event) => {
      if (event.key === 'Escape' && nav.classList.contains('open')) {
        close();
        toggle.focus();
      }
    });
    window.addEventListener('resize', () => {
      if (window.innerWidth > 1020) close();
    }, { passive: true });
  }

  function setupDialogs() {
    const dialog = $('theme-dialog');
    const open = $('theme-open');
    if (!dialog || !open) return;
    open.addEventListener('click', () => {
      if (!dialog.open) dialog.showModal();
    });
    dialog.querySelectorAll('.dialog-close').forEach((button) => {
      button.addEventListener('click', () => dialog.close());
    });
    dialog.addEventListener('click', (event) => {
      if (event.target === dialog) dialog.close();
    });
    document.addEventListener('keydown', (event) => {
      if (!dialog.open) return;
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      if (event.key === 't' || event.key === 'T') {
        event.preventDefault();
        event.stopImmediatePropagation();
        dialog.close();
      }
    });
  }

  function setupScroll() {
    const topbar = $('topbar');
    const backTop = $('back-top');
    let scheduled = false;
    const update = () => {
      scheduled = false;
      const top = window.scrollY || document.documentElement.scrollTop || 0;
      const max = Math.max(0, document.documentElement.scrollHeight - window.innerHeight);
      if (topbar) topbar.style.setProperty('--progress', String(max ? Math.min(1, top / max) : 0));
      if (backTop) backTop.classList.toggle('show', top > 560);
    };
    const schedule = () => {
      if (scheduled) return;
      scheduled = true;
      window.requestAnimationFrame(update);
    };
    window.addEventListener('scroll', schedule, { passive: true });
    window.addEventListener('resize', schedule, { passive: true });
    if (backTop) backTop.addEventListener('click', () => window.scrollTo(0, 0));
    update();
  }

  function setupActiveNav() {
    const links = Array.from(document.querySelectorAll('.nav a[href^="#"]'));
    if (!links.length || !('IntersectionObserver' in window)) return;
    const byId = new Map(links.map((link) => [link.getAttribute('href').slice(1), link]));
    const clear = () => links.forEach((link) => link.classList.remove('active'));
    const observer = new IntersectionObserver((entries) => {
      entries.forEach((entry) => {
        if (!entry.isIntersecting) return;
        clear();
        byId.get(entry.target.id)?.classList.add('active');
      });
    }, { rootMargin: '-38% 0px -55% 0px' });
    byId.forEach((_, id) => {
      const section = document.getElementById(id);
      if (section) observer.observe(section);
    });
  }

  function setupConsole() {
    const consoleEl = $('console');
    const rows = Array.from(document.querySelectorAll('.term-row'));
    const detailName = $('detail-name');
    const detailDesc = $('detail-desc');
    const popup = $('run-popup');
    const popupTitle = $('popup-title');
    const popupOutput = $('popup-output');
    const popupClose = $('popup-close');
    const popupYes = $('popup-yes');
    const popupNo = $('popup-no');
    const popupYesLabel = $('popup-yes-label');
    const popupNoLabel = $('popup-no-label');
    const runButton = $('run-preview');
    const filterWrap = $('console-filter');
    const filterInput = $('console-filter-input');
    const filterCount = $('console-filter-count');
    const emptyState = $('term-empty');
    const themeDialog = $('theme-dialog');
    const replayButton = $('preview-replay');
    const titleView = $('console-title-view');
    const footer = $('term-footer');
    const helpPopup = $('help-popup');
    const helpScroll = $('help-scroll');
    const helpClose = $('help-close');
    if (!consoleEl || !rows.length) return;

    const reduce = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)');
    let selectedRow = rows.find((row) => row.classList.contains('selected')) || rows[0];
    let lastTrigger = null;
    let hovering = false;
    let popupState = 'confirm';
    let popupRows = [];
    let popupTimer = 0;
    let replayTimer = 0;
    let multiSelect = false;
    const selectedIds = new Set();

    rows.forEach((row) => {
      row.dataset.search = [
        row.dataset.id,
        row.dataset.desc,
        row.dataset.tag,
        row.textContent,
      ].join(' ').toLowerCase();
    });

    const visibleRows = () => rows.filter((row) => !row.hidden);
    const syncActive = () => {
      consoleEl.classList.toggle('keyboard-ready', hovering || consoleEl.contains(document.activeElement));
    };

    const selectRow = (row) => {
      if (!row) return;
      selectedRow = row;
      rows.forEach((item) => {
        const selected = item === row;
        item.classList.toggle('selected', selected);
        item.setAttribute('aria-pressed', String(selected));
      });
      if (detailName) detailName.textContent = row.dataset.id || '';
      if (detailDesc) detailDesc.textContent = row.dataset.desc || '';
    };

    const selectedRows = () => rows.filter((row) => selectedIds.has(row.dataset.id));

    const syncFooter = () => {
      if (!footer) return;
      const keys = multiSelect
        ? [
            ['Space', 'select'],
            ['A', 'all safe'],
            ['x/X', 'clear'],
            ['Enter', 'run selected'],
            ['m/Esc', 'exit multi'],
            ['?', 'help'],
          ]
        : [
            ['j/k', 'move'],
            ['Enter', 'run'],
            ['m', 'multi-select'],
            ['/', 'filter'],
            ['t', 'theme'],
            ['?', 'help'],
            ['q', 'quit'],
          ];
      footer.replaceChildren(...keys.map(([key, label]) => {
        const span = document.createElement('span');
        const badge = document.createElement('span');
        badge.className = 'key';
        badge.textContent = key;
        span.append(badge, document.createTextNode(` ${label}`));
        return span;
      }));
    };

    const syncMultiUi = () => {
      consoleEl.classList.toggle('multi-select', multiSelect);
      rows.forEach((row) => {
        const checked = multiSelect && selectedIds.has(row.dataset.id);
        row.classList.toggle('checked', checked);
        const check = row.querySelector('.term-check');
        if (check) check.textContent = checked ? '[x]' : '[ ]';
      });
      if (titleView) {
        titleView.textContent = multiSelect
          ? `targets · multi-select: ${selectedIds.size} selected`
          : 'targets';
      }
      syncFooter();
    };

    const toggleMultiSelect = () => {
      multiSelect = !multiSelect;
      if (!multiSelect) selectedIds.clear();
      syncMultiUi();
      toast(multiSelect ? 'Multi-select on: Space toggles rows, Esc exits' : 'Multi-select off');
    };

    const toggleRowSelection = (row) => {
      if (!multiSelect || !row) return;
      const id = row.dataset.id;
      if (!id) return;
      if (!selectedIds.delete(id)) selectedIds.add(id);
      syncMultiUi();
    };

    const selectVisibleSafe = () => {
      if (!multiSelect) return;
      rows.forEach((row) => {
        if (!row.hidden && row.dataset.tag !== 'opt-in' && row.dataset.id) selectedIds.add(row.dataset.id);
      });
      syncMultiUi();
    };

    const clearSelection = () => {
      if (!multiSelect) return;
      selectedIds.clear();
      syncMultiUi();
    };

    const openHelp = () => {
      if (!helpPopup) return;
      helpPopup.hidden = false;
      if (helpScroll) {
        helpScroll.scrollTop = 0;
        helpScroll.focus({ preventScroll: true });
      }
    };

    const closeHelp = () => {
      if (!helpPopup || helpPopup.hidden) return;
      helpPopup.hidden = true;
      consoleEl.focus({ preventScroll: true });
    };

    const applyConsoleFilter = (value) => {
      const query = value.trim().toLowerCase();
      let shown = 0;
      rows.forEach((row) => {
        const match = !query || row.dataset.search.includes(query);
        row.hidden = !match;
        if (match) shown += 1;
      });
      if (emptyState) emptyState.hidden = shown !== 0;
      if (filterCount) filterCount.textContent = `${shown} target${shown === 1 ? '' : 's'}`;
      if (!shown) {
        selectedRow = null;
        rows.forEach((row) => {
          row.classList.remove('selected');
          row.setAttribute('aria-pressed', 'false');
        });
        if (detailName) detailName.textContent = 'No match';
        if (detailDesc) detailDesc.textContent = 'Try a different filter.';
        if (runButton) runButton.disabled = true;
        return;
      }
      if (runButton) runButton.disabled = false;
      if (!selectedRow || selectedRow.hidden) selectRow(visibleRows()[0]);
    };

    const openFilter = () => {
      if (!filterWrap || !filterInput) return;
      filterWrap.hidden = false;
      filterInput.focus();
      filterInput.select();
    };

    const resetFilter = () => {
      if (filterInput) filterInput.value = '';
      if (filterWrap) filterWrap.hidden = true;
      applyConsoleFilter('');
    };

    const moveSelection = (delta) => {
      const list = visibleRows();
      if (!list.length) return;
      let index = selectedRow ? list.indexOf(selectedRow) : -1;
      if (index === -1) index = delta > 0 ? 0 : list.length - 1;
      else index = (index + delta + list.length) % list.length;
      selectRow(list[index]);
    };

    const clearPopupTimer = () => {
      if (!popupTimer) return;
      window.clearInterval(popupTimer);
      popupTimer = 0;
    };

    const setPopupState = (state) => {
      popupState = state;
      if (!popupYes || !popupNo) return;
      const finished = state === 'cancelled' || state === 'done';
      popupYes.hidden = finished;
      popupYes.disabled = state === 'running';
      popupNo.disabled = state === 'running';
      if (popupYesLabel) popupYesLabel.textContent = state === 'running' ? 'Running...' : 'Run cleanup';
      if (popupNoLabel) popupNoLabel.textContent = finished ? 'Close' : 'Cancel';
      const key = popupNo.querySelector('.popup-key');
      if (key) key.textContent = finished ? 'Esc' : 'n';
    };

    const closePopup = () => {
      if (!popup || popup.hidden) return;
      clearPopupTimer();
      popup.hidden = true;
      popupRows = [];
      setPopupState('confirm');
      if (lastTrigger && document.contains(lastTrigger)) lastTrigger.focus();
      lastTrigger = null;
    };

    const rowIds = (list) => list.map((row) => row.dataset.id || 'target').join(' ');

    const confirmText = (list) => {
      const lines = [`$ fwclx clean ${rowIds(list)}`, ''];
      list.forEach((row) => {
        lines.push(`target ${row.dataset.id || 'target'}`);
        lines.push(`size   ${row.dataset.size || '0 MiB'} reclaimable`);
        lines.push(`note   ${row.dataset.desc || 'Cleanup preview'}`);
        lines.push('');
      });
      lines.push('Dry run complete. Nothing was deleted.');
      lines.push('Run the dummy cleanup?  [y] yes  [n] no');
      return lines.join('\n');
    };

    const openPopup = (targetRows, trigger) => {
      const list = (Array.isArray(targetRows) ? targetRows : [targetRows]).filter(Boolean);
      if (!popup || !list.length) return;
      clearPopupTimer();
      popupRows = list;
      lastTrigger = trigger || runButton || null;
      if (popupTitle) popupTitle.textContent = `fwclx clean ${rowIds(list)}`;
      if (popupOutput) popupOutput.textContent = confirmText(list);
      setPopupState('confirm');
      popup.hidden = false;
      if (popupNo) popupNo.focus();
    };

    const cancelCleanup = () => {
      if (!popup || popup.hidden || popupState !== 'confirm' || !popupRows.length) return;
      clearPopupTimer();
      if (popupOutput) {
        popupOutput.textContent = [
          `$ fwclx clean ${rowIds(popupRows)}`,
          '',
          'Cancelled. Nothing was touched.',
        ].join('\n');
      }
      setPopupState('cancelled');
      if (popupNo) popupNo.focus();
    };

    const startCleanup = () => {
      if (!popup || popup.hidden || popupState !== 'confirm' || !popupRows.length) return;
      const lines = [`$ fwclx clean ${rowIds(popupRows)} --apply`, ''];
      popupRows.forEach((row) => {
        lines.push(`scan   ${row.dataset.id || 'target'}`);
        lines.push(`size   ${row.dataset.size || '0 MiB'} reclaimable`);
      });
      lines.push(
        'clean  clearing cached entries...',
        `done   ${popupRows.length} target${popupRows.length === 1 ? '' : 's'} processed (illustrative)`,
        '',
        'Preview only. No real files were touched.',
      );
      setPopupState('running');
      if (!popupOutput) {
        setPopupState('done');
        return;
      }
      if (reduce && reduce.matches) {
        popupOutput.textContent = lines.join('\n');
        setPopupState('done');
        if (popupNo) popupNo.focus();
        return;
      }
      let step = 0;
      popupOutput.textContent = lines.slice(0, 2).join('\n');
      popupTimer = window.setInterval(() => {
        step += 1;
        if (step >= lines.length) {
          clearPopupTimer();
          setPopupState('done');
          if (popupNo) popupNo.focus();
          return;
        }
        popupOutput.textContent = lines.slice(0, step + 1).join('\n');
      }, 150);
    };

    const replay = () => {
      if (reduce && reduce.matches) return;
      window.clearTimeout(replayTimer);
      consoleEl.classList.remove('replaying');
      if (replayButton) replayButton.classList.remove('spinning');
      void consoleEl.offsetWidth;
      consoleEl.classList.add('replaying');
      if (replayButton) replayButton.classList.add('spinning');
      replayTimer = window.setTimeout(() => {
        consoleEl.classList.remove('replaying');
        if (replayButton) replayButton.classList.remove('spinning');
      }, 1400);
    };

    const toggleThemeDialog = () => {
      if (!themeDialog) return;
      if (themeDialog.open) themeDialog.close();
      else themeDialog.showModal();
    };

    const quitPreview = () => {
      resetFilter();
      multiSelect = false;
      selectedIds.clear();
      syncMultiUi();
      hovering = false;
      if (consoleEl.contains(document.activeElement) && document.activeElement instanceof HTMLElement) {
        document.activeElement.blur();
      }
      consoleEl.classList.remove('keyboard-ready');
      toast('Preview closed. Click the terminal to resume.');
    };

    rows.forEach((row) => {
      row.addEventListener('click', () => selectRow(row));
      row.addEventListener('dblclick', () => {
        if (!multiSelect) openPopup([row], row);
      });
    });
    selectRow(selectedRow);
    syncMultiUi();

    if (runButton) {
      runButton.addEventListener('click', () => {
        const chosen = multiSelect ? selectedRows() : [selectedRow];
        if (!chosen.length) {
          toast('Select at least one row with Space first');
          return;
        }
        openPopup(chosen, runButton);
      });
    }
    if (helpClose) helpClose.addEventListener('click', closeHelp);
    if (helpPopup) {
      helpPopup.addEventListener('click', (event) => {
        if (event.target === helpPopup) closeHelp();
      });
    }
    if (popupClose) popupClose.addEventListener('click', closePopup);
    if (popupYes) {
      popupYes.addEventListener('click', () => {
        if (popupState === 'confirm') startCleanup();
      });
    }
    if (popupNo) {
      popupNo.addEventListener('click', () => {
        if (popupState === 'confirm') cancelCleanup();
        else if (popupState === 'cancelled' || popupState === 'done') closePopup();
      });
    }
    if (popup) {
      popup.addEventListener('click', (event) => {
        if (event.target === popup) closePopup();
      });
    }

    if (filterInput) {
      filterInput.addEventListener('input', () => applyConsoleFilter(filterInput.value));
      filterInput.addEventListener('keydown', (event) => {
        if (event.key === 'Escape') {
          event.preventDefault();
          event.stopPropagation();
          resetFilter();
          consoleEl.focus({ preventScroll: true });
        } else if (event.key === 'Enter') {
          event.preventDefault();
          if (!filterInput.value.trim()) resetFilter();
          else filterInput.blur();
          consoleEl.focus({ preventScroll: true });
        }
      });
      filterInput.addEventListener('blur', () => {
        if (!filterInput.value.trim() && filterWrap) filterWrap.hidden = true;
      });
    }

    consoleEl.addEventListener('pointerenter', () => {
      hovering = true;
      syncActive();
    });
    consoleEl.addEventListener('pointerleave', () => {
      hovering = false;
      syncActive();
    });
    consoleEl.addEventListener('focusin', syncActive);
    consoleEl.addEventListener('focusout', () => {
      window.requestAnimationFrame(syncActive);
    });
    consoleEl.addEventListener('click', (event) => {
      if (event.target instanceof Element && event.target.closest('button, input')) return;
      consoleEl.focus({ preventScroll: true });
    });

    document.addEventListener('keydown', (event) => {
      if (!helpPopup || helpPopup.hidden) return;
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      const key = event.key;
      const close = key === 'Escape' || key === 'q' || key === 'Q' || key === '?';
      const nav = ['j', 'k', 'ArrowDown', 'ArrowUp', 'PageDown', 'PageUp', 'Home', 'End'];
      if (!close && !nav.includes(key)) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      if (close) {
        closeHelp();
        return;
      }
      if (!helpScroll) return;
      const page = Math.max(40, helpScroll.clientHeight - 36);
      if (key === 'j' || key === 'ArrowDown') helpScroll.scrollTop += 32;
      else if (key === 'k' || key === 'ArrowUp') helpScroll.scrollTop -= 32;
      else if (key === 'PageDown') helpScroll.scrollTop += page;
      else if (key === 'PageUp') helpScroll.scrollTop -= page;
      else if (key === 'Home') helpScroll.scrollTop = 0;
      else if (key === 'End') helpScroll.scrollTop = helpScroll.scrollHeight;
    });

    document.addEventListener('keydown', (event) => {
      if (!popup || popup.hidden) return;
      if (helpPopup && !helpPopup.hidden) return;
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      if (event.target instanceof Element && event.target.closest('input, textarea, select, [contenteditable="true"]')) return;
      if (event.key === 'Escape') {
        event.preventDefault();
        closePopup();
      } else if (event.key === 'y' || event.key === 'Y') {
        if (popupState === 'confirm') {
          event.preventDefault();
          startCleanup();
        }
      } else if (event.key === 'n' || event.key === 'N') {
        event.preventDefault();
        if (popupState === 'confirm') cancelCleanup();
        else if (popupState === 'cancelled' || popupState === 'done') closePopup();
      } else if (popupState === 'confirm' && popupOutput) {
        const page = Math.max(32, popupOutput.clientHeight - 36);
        if (event.key === 'j' || event.key === 'ArrowDown') {
          event.preventDefault();
          popupOutput.scrollTop += 32;
        } else if (event.key === 'k' || event.key === 'ArrowUp') {
          event.preventDefault();
          popupOutput.scrollTop -= 32;
        } else if (event.key === 'PageDown') {
          event.preventDefault();
          popupOutput.scrollTop += page;
        } else if (event.key === 'PageUp') {
          event.preventDefault();
          popupOutput.scrollTop -= page;
        } else if (event.key === 'Home') {
          event.preventDefault();
          popupOutput.scrollTop = 0;
        } else if (event.key === 'End') {
          event.preventDefault();
          popupOutput.scrollTop = popupOutput.scrollHeight;
        }
      }
    });

    document.addEventListener('keydown', (event) => {
      if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey) return;
      if (popup && !popup.hidden) return;
      if (helpPopup && !helpPopup.hidden) return;
      if (document.querySelector('dialog[open]')) return;
      const target = event.target;
      if (target instanceof Element && target.closest('input, textarea, select, [contenteditable="true"]')) return;
      const focused = document.activeElement;
      const focusInside = consoleEl.contains(focused);
      const focusElsewhere = focused && focused !== document.body && !focusInside;
      if (!(focusInside || (hovering && !focusElsewhere))) return;
      const key = event.key;
      if (key === 'j' || key === 'ArrowDown') {
        event.preventDefault();
        moveSelection(1);
      } else if (key === 'k' || key === 'ArrowUp') {
        event.preventDefault();
        moveSelection(-1);
      } else if (key === 'g' || key === 'G') {
        const list = visibleRows();
        if (!list.length) return;
        event.preventDefault();
        selectRow(key === 'g' ? list[0] : list[list.length - 1]);
      } else if (key === 'Enter') {
        if (target instanceof Element) {
          const control = target.closest('button');
          if (control && control.id !== 'run-preview' && !control.classList.contains('term-row')) return;
        }
        const chosen = multiSelect ? selectedRows() : (selectedRow ? [selectedRow] : []);
        if (!chosen.length) {
          if (multiSelect) toast('Select at least one row with Space first');
          return;
        }
        event.preventDefault();
        const trigger = target instanceof Element ? target.closest('button') || selectedRow : selectedRow;
        openPopup(chosen, trigger);
      } else if (key === 'm') {
        event.preventDefault();
        toggleMultiSelect();
      } else if (key === ' ') {
        if (!multiSelect) return;
        event.preventDefault();
        toggleRowSelection(selectedRow);
      } else if (key === 'A') {
        if (!multiSelect) return;
        event.preventDefault();
        selectVisibleSafe();
      } else if (key === 'x' || key === 'X') {
        if (!multiSelect) return;
        event.preventDefault();
        clearSelection();
      } else if (key === '?') {
        event.preventDefault();
        openHelp();
      } else if (key === '/') {
        event.preventDefault();
        openFilter();
      } else if (key === 't' || key === 'T') {
        event.preventDefault();
        toggleThemeDialog();
      } else if (key === 'r' || key === 'R') {
        event.preventDefault();
        resetFilter();
        multiSelect = false;
        selectedIds.clear();
        syncMultiUi();
        replay();
        toast(`Rescanned ${rows.length} illustrative targets`);
      } else if (key === 'Escape') {
        event.preventDefault();
        if (multiSelect) toggleMultiSelect();
        else if (filterInput && filterInput.value.trim()) {
          resetFilter();
          toast('Filter cleared');
        } else if (filterWrap && !filterWrap.hidden) resetFilter();
        else quitPreview();
      } else if (key === 'q' || key === 'Q') {
        event.preventDefault();
        if (multiSelect) toggleMultiSelect();
        else quitPreview();
      }
    });

    if (replayButton) replayButton.addEventListener('click', replay);
    window.setTimeout(replay, 320);
  }

  async function setupFilters() {
    const buttons = Array.from(document.querySelectorAll('.filter-btn'));
    const ledger = $('target-ledger');
    const count = $('target-count');
    if (!buttons.length || !ledger) return;
    let targets;
    try {
      const response = await fetch('targets.json');
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      targets = await response.json();
    } catch {
      if (count) count.textContent = 'Target catalog unavailable. Rebuild the site or check the connection.';
      return;
    }

    const items = targets.map((target) => {
      const risk = target.privileged ? 'root' : target.safe_default ? 'safe' : 'opt-in';
      const article = document.createElement('article');
      article.className = 'target-item';
      article.dataset.tag = risk;
      article.dataset.category = target.category || '';

      const head = document.createElement('div');
      head.className = 'target-head';
      const name = document.createElement('span');
      name.className = 'target-name';
      name.textContent = target.id;
      const tag = document.createElement('span');
      tag.className = `tag ${risk === 'root' ? 'tag-root' : risk === 'safe' ? 'tag-safe' : 'tag-opt'}`;
      tag.textContent = risk === 'root' ? '(root)' : risk === 'safe' ? '(safe)' : '(opt-in)';
      head.append(name, tag);

      const description = document.createElement('p');
      description.textContent = target.description;
      article.append(head, description);
      if (target.warning) {
        const warning = document.createElement('p');
        warning.className = 'target-warning';
        warning.textContent = target.warning;
        article.append(warning);
      }
      return article;
    });
    ledger.replaceChildren(...items);
    buttons.forEach((button) => {
      const total = button.dataset.filter === 'all'
        ? items.length
        : items.filter((item) => item.dataset.tag === button.dataset.filter).length;
      const badge = button.querySelector('span');
      if (badge) badge.textContent = String(total);
    });

    const apply = (filter) => {
      let shown = 0;
      buttons.forEach((button) => {
        button.setAttribute('aria-pressed', String(button.dataset.filter === filter));
      });
      items.forEach((item) => {
        const visible = filter === 'all' || item.dataset.tag === filter;
        item.hidden = !visible;
        if (visible) shown += 1;
      });
      if (count) count.textContent = `Showing ${shown} of ${items.length} targets`;
    };
    buttons.forEach((button) => {
      button.addEventListener('click', () => apply(button.dataset.filter || 'all'));
    });
  }

  function init() {
    buildThemes();
    setupCopy();
    setupMenu();
    setupDialogs();
    setupScroll();
    setupActiveNav();
    setupConsole();
    setupFilters();
    const saved = root.dataset.theme || 'catppuccin-mocha';
    setTheme(THEMES.some(([id]) => id === saved) ? saved : 'catppuccin-mocha', false);
  }

  init();
})();
