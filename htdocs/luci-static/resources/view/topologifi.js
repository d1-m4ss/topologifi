'use strict';
'require view';
'require rpc';

/* Display only: the router sends a finished SVG, this page moves and zooms it.
   It asks for a new one every few seconds while the tab is visible. */

const callRender = rpc.declare({ object: 'topologifi', method: 'render', params: [ 'fold', 'show' ], reject: true });
const callAlias = rpc.declare({ object: 'topologifi', method: 'alias', params: [ 'mac', 'name', 'icon' ], reject: true });

const callKnown = rpc.declare({ object: 'topologifi', method: 'known', params: [ 'macs' ], reject: true });

const INTERVAL = 5000;
/* traffic needs two readings: ask for the second one sooner */
const SOON = 2200;
const KEY = 'luci-app-topologifi';
const DEFAULTS = [ 'signal', 'vpn', 'new' ];
const KINDS = [ 'computer', 'laptop', 'phone', 'iphone', 'tablet', 'reader', 'screen', 'server', 'camera', 'plug', 'speaker', 'watch', 'console', 'printer', 'router', 'device' ];
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

/* toolbar icons: Tabler Icons, MIT licence, see NOTICE */
const FRAME = '<path d="M4 6a2 2 0 0 1 2 -2h12a2 2 0 0 1 2 2v12a2 2 0 0 1 -2 2h-12a2 2 0 0 1 -2 -2l0 -12"/><path d="M9 4v16"/>';
const GLASS = '<path d="M3 10a7 7 0 1 0 14 0a7 7 0 1 0 -14 0"/><path d="M21 21l-6 -6"/>';
const ICONS = {
	hide: FRAME + '<path d="M15 10l-2 2l2 2"/>',
	show: FRAME + '<path d="M14 10l2 2l-2 2"/>',
	find: GLASS,
	refresh: '<path d="M20 11a8.1 8.1 0 0 0 -15.5 -2m-.5 -4v4h4"/><path d="M4 13a8.1 8.1 0 0 0 15.5 2m.5 4v-4h-4"/>',
	router: '<path d="M11.5 12a.5 .5 0 1 0 1 0a.5 .5 0 1 0 -1 0" fill="currentColor"/><path d="M5 12a7 7 0 1 0 14 0a7 7 0 1 0 -14 0"/><path d="M12 3l0 2"/><path d="M3 12l2 0"/><path d="M12 19l0 2"/><path d="M19 12l2 0"/>',
	all: '<path d="M16 4l4 0l0 4"/><path d="M14 10l6 -6"/><path d="M8 20l-4 0l0 -4"/><path d="M4 20l6 -6"/><path d="M16 20l4 0l0 -4"/><path d="M14 14l6 6"/><path d="M8 4l-4 0l0 4"/><path d="M4 4l6 6"/>',
	closer: GLASS + '<path d="M7 10l6 0"/><path d="M10 7l0 6"/>',
	farther: GLASS + '<path d="M7 10l6 0"/>',
	download: '<path d="M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2 -2v-2"/><path d="M7 11l5 5l5 -5"/><path d="M12 4l0 12"/>',
	full: '<path d="M4 8v-2a2 2 0 0 1 2 -2h2"/><path d="M4 16v2a2 2 0 0 0 2 2h2"/><path d="M16 4h2a2 2 0 0 1 2 2v2"/><path d="M16 20h2a2 2 0 0 0 2 -2v-2"/>',
	small: '<path d="M15 19v-2a2 2 0 0 1 2 -2h2"/><path d="M15 5v2a2 2 0 0 0 2 2h2"/><path d="M5 15h2a2 2 0 0 1 2 2v2"/><path d="M5 9h2a2 2 0 0 0 2 -2v-2"/>'
};
const icon = (name) => {
	const span = document.createElement('span');
	span.className = 'tp-i';
	span.innerHTML = '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" ' +
		'stroke-linecap="round" stroke-linejoin="round">' + ICONS[name] + '</svg>';
	return span;
};

/* hand a finished file to the browser */
const keep = (blob, name) => {
	const link = document.createElement('a');
	link.href = URL.createObjectURL(blob);
	link.download = name;
	document.body.append(link);
	link.click();
	link.remove();
	setTimeout(() => URL.revokeObjectURL(link.href), 10000);
};

/* host names come from the network: only ever set as text */
const text = (tag, value, cls) => {
	const el = document.createElement(tag);
	el.textContent = value;
	if (cls)
		el.className = cls;
	return el;
};

return view.extend({
	handleSave: null,
	handleSaveApply: null,
	handleReset: null,

	render() {
		/* the tab of this page carries our mark; other LuCI pages keep theirs */
		document.querySelectorAll('link[rel~="icon"]').forEach((link) => link.remove());
		document.head.appendChild(E('link', { 'rel': 'icon', 'type': 'image/svg+xml', 'href': L.resource('topologifi/icon.svg') }));
		let saved = {};
		try { saved = JSON.parse(localStorage.getItem(KEY)) || {}; } catch (e) {}
		this.show = new Set(saved.show || DEFAULTS);
		/* choices saved before there were new devices to mark */
		if (saved.show && !saved.v)
			this.show.add('new');
		this.fold = new Set(saved.fold || []);
		this.infra = !!saved.infra;
		this.down = !!saved.down;
		/* asked for less motion: the dashes stand still (the picture is drawn without them) */
		this.calm = window.matchMedia('(prefers-reduced-motion: reduce)');
		/* the layout stays, so the view keeps its place; Safari before 14 knows only addListener */
		const calmer = () => this.change();
		if (this.calm.addEventListener)
			this.calm.addEventListener('change', calmer);
		else if (this.calm.addListener)
			this.calm.addListener(calmer);
		this.collapsed = !!saved.collapsed;
		this.unknown = [];
		this.matches = [];
		this.found = null;
		this.x = this.y = 0;
		this.k = 1;
		this.data = null;
		this.seen = new Map();

		this.canvas = E('div', { 'class': 'tp-canvas' });
		this.viewport = E('div', { 'class': 'tp-view' }, [ this.canvas ]);
		this.status = E('span', { 'class': 'tp-status' }, _('Loading…'));
		this.offline = E('em', {});
		this.ports = E('div', {});
		this.events = E('div', { 'class': 'tp-events' });
		this.card = E('div', { 'class': 'tp-card', 'hidden': '' });

		const boxes = new Map();
		const option = (key, label, cls, extra, hint) => {
			boxes.set(key, E('input', { 'type': 'checkbox', 'checked': this.show.has(key) ? '' : null, 'change': (ev) => {
				ev.target.checked ? this.show.add(key) : this.show.delete(key);
				this.store();
				this.change();
			} }));
			return E('label', { 'class': cls || '', 'title': hint || '' }, [ boxes.get(key), E('span', {}, label), extra || '' ]);
		};
		/* on a narrow screen the filters start folded, the picture is what matters */
		const wide = window.innerWidth > 800;
		const group = (title, content, cls) => E('details', { 'open': wide ? '' : null, 'class': cls || '' }, [ E('summary', {}, title), ...content ]);
		const button = (label, title, fn) => E('button', { 'type': 'button', 'class': 'btn cbi-button', 'title': title, 'click': fn }, label);
		/* a toolbar button says what it does; on a phone only the icon is left */
		const tool = (name, label, fn) => button([ icon(name), E('span', { 'class': 'tp-t' }, label) ], label, fn);
		/* two buttons of which one is pressed */
		const choice = (labels, current, pick) => {
			const buttons = labels.map(([ label, title ], i) => button(label, title, () => {
				buttons.forEach((b, j) => b.classList.toggle('tp-on', i == j));
				pick(i == 1);
				this.store();
			}));
			buttons[current ? 1 : 0].classList.add('tp-on');
			return E('div', { 'class': 'tp-choice' }, buttons);
		};
		const clear = () => {
			this.show = new Set(DEFAULTS);
			this.fold.clear();
			boxes.forEach((box, key) => box.checked = this.show.has(key));
			this.store();
			this.change();
		};

		this.mine = button('', _('Mark every new device as yours'), () => {
			if (confirm(_('Mark all new devices as yours (%d)?').format(this.unknown.length)))
				this.recognise(this.unknown);
		});
		this.mine.classList.add('tp-mine');
		this.mine.hidden = true;

		const panel = E('div', { 'class': 'tp-panel' }, [
			choice([ [ _('Topology'), '' ], [ _('Infrastructure'), '' ] ], this.infra, (infra) => {
				this.infra = infra;
				this.data = null;
				this.mode();
				this.change();
			}),
			/* a screen that is wide but not tall suits a map that grows downwards */
			choice([ [ _('Left to right'), _('The map grows to the right') ], [ _('Top to bottom'), _('The map grows downwards') ] ], this.down, (down) => {
				this.down = down;
				this.data = null;
				this.change();
			}),
			option('traffic', _('Show internet traffic'), 'tp-switch'),
			group(_('Device status'), [
				option('offline', _('Offline'), '', this.offline), option('idle', _('Unused ports')),
				option('new', _('Mark new devices'), '', '', _('New: no static lease, not renamed and not confirmed by you')),
				this.mine
			], 'tp-clients'),
			group(_('Labels'), [
				option('ssid', _('SSID')), option('signal', _('Signal'), 'tp-clients'), option('channel', _('Channel')),
				option('wifi', _('Wi-Fi rate'), 'tp-clients'), option('wired', _('Wired speed'), 'tp-clients')
			]),
			group(_('Networks'), [
				option('vpn', _('VPN and containers')),
				option('provider', _('Provider name'), '', '', _('Asks Cloudflare and Team Cymru over DNS which network your public address belongs to'))
			]),
			group(_('Ports'), [ this.ports ], 'tp-infra-only'),
			group(_('Link changes'), [ this.events ], 'tp-infra-only'),
			E('a', { 'href': '#', 'click': (ev) => { ev.preventDefault(); clear(); } }, _('Clear filters')),
			this.status
		]);

		this.query = E('input', { 'type': 'search', 'placeholder': _('Name, IP or MAC'), 'input': () => this.search(), 'keydown': (ev) => {
			if (ev.key == 'Enter') {
				ev.preventDefault();
				this.go(this.at + (ev.shiftKey ? -1 : 1));
			}
			else if (ev.key == 'Escape') {
				finding(false);
			}
		} });
		this.count = E('span', { 'class': 'tp-status' });
		const find = E('div', { 'class': 'tp-find', 'hidden': '' }, [ this.query, this.count ]);
		const finding = (open) => {
			find.hidden = !open;
			if (open)
				return this.query.focus();
			this.query.value = '';
			this.search();
		};
		const formats = E('div', { 'class': 'tp-menu', 'hidden': '' }, [ 'png', 'svg' ].map((kind) =>
			button(kind.toUpperCase(), _('Save the map as a %s file').format(kind.toUpperCase()), () => {
				formats.hidden = true;
				this.download(kind).catch((e) => this.status.textContent = _('Not saved: %s').format(e.message));
			})));
		this.sidebar = tool('hide', _('Hide filters'), () => {
			this.collapsed = !this.collapsed;
			this.store();
			this.mode();
		});

		this.expand = tool('full', _('Full screen'), () => this.full(!this.layout.classList.contains('tp-full')));
		this.expand.classList.add('tp-expand');
		/* Esc and the browser's own button leave full screen too */
		document.addEventListener('fullscreenchange', () => {
			if (!document.fullscreenElement && this.layout.classList.contains('tp-full'))
				this.full(false);
		});
		document.addEventListener('keydown', (ev) => {
			if (ev.key == 'Escape' && ev.target.tagName != 'INPUT' && !document.fullscreenElement && this.layout.classList.contains('tp-full'))
				this.full(false);
		});

		this.layout = E('div', { 'class': 'tp-layout' }, [
			panel,
			E('div', { 'class': 'tp-frame' }, [
				E('div', { 'class': 'tp-tools' }, [
					this.sidebar,
					E('span', { 'class': 'tp-drop' }, [ tool('find', _('Find'), () => finding(find.hidden)), find ]),
					tool('refresh', _('Refresh'), () => this.refresh()),
					tool('router', _('Go to router'), () => this.center()),
					tool('all', _('Whole map'), () => this.fit(0.1)),
					E('span', { 'class': 'tp-zoom' }, [
						tool('closer', _('Zoom in'), () => this.zoom(1.25)),
						tool('farther', _('Zoom out'), () => this.zoom(0.8))
					]),
					E('span', { 'class': 'tp-drop tp-end' }, [ tool('download', _('Download'), () => formats.hidden = !formats.hidden), formats ]),
					this.expand
				]),
				E('div', { 'class': 'tp-stage' }, [ this.viewport, this.card ])
			])
		]);

		this.bind();
		let width = 0;
		new ResizeObserver(() => {
			if (width && width != this.viewport.clientWidth)
				this.fit(0.6);
			width = this.viewport.clientWidth;
		}).observe(this.viewport);
		this.mode();
		document.addEventListener('visibilitychange', () => {
			clearTimeout(this.timer);
			if (!document.hidden)
				this.refresh();
		});
		requestAnimationFrame(() => this.refresh());
		this.sheet = E('link', { 'rel': 'stylesheet', 'href': L.resource('topologifi/topologifi.css') });
		return E('div', {}, [
			this.sheet,
			E('h2', {}, [ E('img', { 'class': 'tp-logo', 'src': L.resource('topologifi/icon.svg'), 'alt': '' }), _('Topology') ]),
			this.layout
		]);
	},

	mode() {
		this.layout.classList.toggle('tp-infra', this.infra);
		this.layout.classList.toggle('tp-collapsed', this.collapsed);
		const label = this.collapsed ? _('Show filters') : _('Hide filters');
		this.sidebar.title = label;
		this.sidebar.replaceChildren(icon(this.collapsed ? 'show' : 'hide'), E('span', { 'class': 'tp-t' }, label));
	},

	/* the whole screen for the map; a browser that cannot give it to a part of a
	   page (an iPhone) gets the window filled instead */
	full(on) {
		this.layout.classList.toggle('tp-full', on);
		const label = on ? _('Exit full screen') : _('Full screen');
		this.expand.title = label;
		this.expand.replaceChildren(icon(on ? 'small' : 'full'), E('span', { 'class': 'tp-t' }, label));
		if (on)
			this.layout.requestFullscreen?.().catch(() => {});
		else if (document.fullscreenElement == this.layout)
			document.exitFullscreen();
	},

	store() {
		try {
			localStorage.setItem(KEY, JSON.stringify({ v: 2, show: [ ...this.show ], fold: [ ...this.fold ],
				infra: this.infra, down: this.down, collapsed: this.collapsed }));
		} catch (e) {}
	},

	/* devices whose name, address or MAC contains what was typed */
	collect() {
		const wanted = this.query.value.trim().toLowerCase();
		if (!wanted)
			return [];
		/* a MAC may be typed without colons or with dashes */
		const mac = /^[0-9a-f]{2}([:-]?[0-9a-f]{2}){2,5}$/.test(wanted) ? wanted.replace(/[:-]/g, '') : null;
		return [ ...this.canvas.querySelectorAll('.tp-node') ].filter((node) => {
			if (!/^(c-|peer-|gateway$)/.test(node.getAttribute('data-id')))
				return false;
			const about = [ ...node.querySelectorAll('title, text') ].map((t) => t.textContent).join('\n').toLowerCase();
			return about.includes(wanted) || (mac && about.replace(/:/g, '').includes(mac));
		});
	},

	search() {
		this.matches = this.collect();
		this.found = null;
		if (this.matches.length)
			return this.go(0);
		this.mark();
		this.count.textContent = this.query.value.trim() ? _('not found; offline devices and folded branches are hidden') : '';
	},

	/* brings the match number `at` to the middle */
	go(at) {
		const total = this.matches.length;
		if (!total)
			return;
		this.at = (at + total) % total;
		const node = this.matches[this.at];
		this.found = node.getAttribute('data-id');
		this.mark();
		const box = node.getBBox();
		this.k = Math.max(this.k, 1);
		this.x = this.viewport.clientWidth / 2 - (box.x + box.width / 2) * this.k;
		this.y = this.viewport.clientHeight / 2 - (box.y + box.height / 2) * this.k;
		this.apply();
		this.count.textContent = '%d / %d'.format(this.at + 1, total);
	},

	/* a frame around the device that was found; drawn again after each answer */
	mark() {
		this.canvas.querySelectorAll('.tp-found').forEach((frame) => frame.remove());
		const node = this.found && this.canvas.querySelector('[data-id="%s"]'.format(CSS.escape(this.found)));
		if (!node)
			return;
		const box = node.getBBox(), frame = document.createElementNS('http://www.w3.org/2000/svg', 'rect');
		const set = { 'class': 'tp-found', x: box.x - 8, y: box.y - 6, width: box.width + 16, height: box.height + 12, rx: 8 };
		Object.entries(set).forEach(([ key, value ]) => frame.setAttribute(key, value));
		node.insertBefore(frame, node.firstChild);
	},

	/* the map as a file that looks the same away from this page */
	async download(kind) {
		if (!this.data)
			return;
		const svg = this.canvas.firstElementChild.cloneNode(true);
		/* the hover texts and ids carry MAC addresses: not for a shared picture */
		svg.querySelectorAll('title, .tp-found').forEach((e) => e.remove());
		svg.querySelectorAll('*').forEach((e) => [ 'data-id', 'data-fold', 'data-name', 'data-kind', 'data-new' ].forEach((a) => e.removeAttribute(a)));
		/* so does the label of a device that has no other name */
		svg.querySelectorAll('text').forEach((t) =>
			t.textContent = t.textContent.replace(/\b[0-9a-f]{2}([:-][0-9a-f]{2}){5}\b/gi, _('unnamed device')));
		for (const image of svg.querySelectorAll('image')) {
			const blob = await fetch(image.getAttribute('href')).then((r) => r.ok ? r.blob() : null);
			if (!blob) {
				image.remove();
				continue;
			}
			image.setAttribute('href', await new Promise((done) => {
				const reader = new FileReader();
				reader.onload = () => done(reader.result);
				reader.readAsDataURL(blob);
			}));
		}
		const look = getComputedStyle(this.layout);
		const css = 'svg{color:%s;font-family:%s}'.format(look.color, look.fontFamily) + [ ...this.sheet.sheet.cssRules ]
			.filter((rule) => rule.selectorText?.startsWith('.tp-svg')).map((rule) => rule.cssText).join('')
			.replace(/var\((--tp-[a-z]+)\)/g, (_, name) => look.getPropertyValue(name).trim());
		const add = (tag, attributes) => {
			const element = document.createElementNS('http://www.w3.org/2000/svg', tag);
			Object.entries(attributes).forEach(([ key, value ]) => element.setAttribute(key, value));
			svg.insertBefore(element, svg.firstChild);
			return element;
		};
		add('rect', { width: '100%', height: '100%', fill: look.getPropertyValue('--tp-bg').trim() });
		add('style', {}).textContent = css;
		const file = new Blob([ new XMLSerializer().serializeToString(svg) ], { type: 'image/svg+xml' });
		const name = 'topology-%s.%s'.format(new Date().toISOString().slice(0, 10), kind);
		if (kind == 'svg')
			return keep(file, name);
		const picture = new Image(), url = URL.createObjectURL(file);
		picture.src = url;
		await picture.decode();
		const { width, height } = this.data;
		/* twice the size for sharp text, less for a huge network */
		const scale = Math.min(2, Math.sqrt(16e6 / (width * height)));
		const canvas = document.createElement('canvas');
		canvas.width = Math.round(width * scale);
		canvas.height = Math.round(height * scale);
		canvas.getContext('2d').drawImage(picture, 0, 0, canvas.width, canvas.height);
		URL.revokeObjectURL(url);
		const png = await new Promise((done) => canvas.toBlob(done, 'image/png'));
		if (!png)
			throw new Error(_('the browser could not draw the picture'));
		keep(png, name);
	},

	recognise(macs) {
		callKnown(macs.join(',')).then((r) => {
			if (r?.error)
				throw new Error(r.error);
			this.details(null);
			this.seen.clear();
			this.refresh();
		}).catch((e) => this.status.textContent = _('Not saved: %s').format(e.message));
	},

	/* light text means a dark theme; checked each time, themes switch live */
	backdrop() {
		this.probe = this.probe || document.createElement('canvas').getContext('2d', { willReadFrequently: true });
		this.probe.fillStyle = getComputedStyle(this.layout).color;
		this.probe.fillRect(0, 0, 1, 1);
		const [ r, g, b ] = this.probe.getImageData(0, 0, 1, 1).data;
		this.layout.classList.toggle('tp-dark', r * 299 + g * 587 + b * 114 > 128000);
	},

	/* what to ask for, which is also the name of the answer */
	wanted() {
		const show = [ ...this.show, ...(this.infra ? [ 'infra' ] : []), ...(this.down ? [ 'down' ] : []), ...(this.calm.matches ? [ 'still' ] : []) ];
		return [ [ ...this.fold ].sort().join(','), show.sort().join(',') ];
	},

	/* a choice seen before is drawn at once, the fresh one follows */
	change() {
		const known = this.seen.get(String(this.wanted()));
		if (known)
			this.paint(known);
		this.refresh();
	},

	paint(r) {
		this.update(r);
		this.status.textContent = _('%d online').format(r.online);
		this.offline.textContent = '(%d)'.format(r.offline);
		this.unknown = r.unknown || [];
		this.mine.hidden = !this.unknown.length;
		this.mine.textContent = _('All mine (%d)').format(this.unknown.length);
		if (!this.infra)
			return;
		if (r.panel)
			this.ports.innerHTML = r.panel;
		else
			this.ports.textContent = _('no hardware ports');
		this.events.replaceChildren(...(r.events?.length ? r.events : [ _('none in the system log') ]).map((e) => text('div', e)));
	},

	refresh() {
		clearTimeout(this.timer);
		this.backdrop();
		if (this.busy) {
			this.again = true;
			return;
		}
		this.busy = true;
		const wanted = this.wanted(), key = String(wanted);
		let wait = INTERVAL;
		callRender(...wanted).then((r) => {
			if (!r || !r.svg)
				throw new Error(r && r.error || _('empty answer'));
			if (this.seen.size > 15)
				this.seen.clear();
			this.seen.set(key, r);
			if (/class="tp-link"[^>]*>measuring…</.test(r.svg))
				wait = SOON;
			/* the choice has changed meanwhile: this answer is already old */
			if (key == String(this.wanted()))
				this.paint(r);
		}).catch((e) => {
			this.status.textContent = _('Cannot read the topology: %s').format(e.message);
		}).then(() => {
			this.busy = false;
			if (this.again) {
				this.again = false;
				this.refresh();
			}
			else if (!document.hidden) {
				this.timer = setTimeout(() => this.refresh(), wait);
			}
		});
	},

	update(r) {
		const old = this.data;
		this.data = r;
		if (old && old.svg === r.svg)
			return;
		/* keep the router where it is when the tree grows or shrinks */
		if (old) {
			this.x += (old.anchor_x - r.anchor_x) * this.k;
			this.y += (old.anchor_y - r.anchor_y) * this.k;
		}
		this.canvas.innerHTML = r.svg;
		/* the new dashes carry on where the old ones were */
		this.canvas.firstElementChild.setCurrentTime(performance.now() / 1000);
		old ? this.apply() : this.fit(0.6);
		this.matches = this.collect();
		this.mark();
	},

	/* details of a node; for a device also its name and picture */
	details(node) {
		this.card.hidden = !node;
		if (!node)
			return;
		const tip = node.querySelector('title')?.textContent;
		const lines = tip ? tip.split('\n') : [ ...node.querySelectorAll('text') ].map((t) => t.textContent);
		const close = E('button', { 'type': 'button', 'class': 'btn cbi-button tp-close', 'click': () => this.details(null) }, '×');
		this.card.replaceChildren(close, ...lines.filter((l) => l).map((l, i) => text('div', l, i ? '' : 'tp-title')));

		const id = node.getAttribute('data-id');
		if (!id.startsWith('c-'))
			return;
		const name = E('input', { 'type': 'text', 'maxlength': 40, 'placeholder': _('Automatic name') });
		name.value = node.getAttribute('data-name') || '';
		const kind = E('select', {}, [ E('option', { 'value': '' }, _('Automatic picture')), ...KINDS.map((k) => E('option', { 'value': k }, k)) ]);
		kind.value = node.getAttribute('data-kind') || '';
		const save = () => callAlias(id.slice(2), name.value, kind.value).then((r) => {
			if (r?.error)
				throw new Error(r.error);
			this.details(null);
			/* the old answers still carry the old name */
			this.seen.clear();
			this.refresh();
		}).catch((e) => this.card.append(text('div', _('Not saved: %s').format(e.message))));
		this.card.append(name, kind, E('button', { 'type': 'button', 'class': 'btn cbi-button cbi-button-save', 'click': save }, _('Save')));
		if (node.hasAttribute('data-new'))
			this.card.append(E('button', { 'type': 'button', 'class': 'btn cbi-button', 'click': () => this.recognise([ id.slice(2) ]) }, _('This is mine')));
	},

	apply() {
		this.canvas.style.transform = `translate(${this.x}px, ${this.y}px) scale(${this.k})`;
	},

	center() {
		if (!this.data)
			return;
		this.x = this.viewport.clientWidth / 2 - this.data.anchor_x * this.k;
		this.y = this.viewport.clientHeight / 2 - this.data.anchor_y * this.k;
		this.apply();
	},

	/* the whole tree, but not smaller than `min`; if it then does not fit, it
	   starts at the left edge with the router half way down, or growing
	   downwards at the top with the router in the middle */
	fit(min) {
		if (!this.data)
			return;
		const w = this.viewport.clientWidth, h = this.viewport.clientHeight;
		const exact = Math.min(w / this.data.width, h / this.data.height, 1);
		this.k = Math.max(exact, min);
		const width = this.data.width * this.k, height = this.data.height * this.k;
		if (this.down) {
			this.x = width > w ? clamp(w / 2 - this.data.anchor_x * this.k, w - width, 0) : (w - width) / 2;
			this.y = Math.max(0, (h - height) / 2);
		}
		else {
			this.x = Math.max(0, (w - width) / 2);
			this.y = height > h ? clamp(h / 2 - this.data.anchor_y * this.k, h - height, 0) : (h - height) / 2;
		}
		this.apply();
	},

	zoom(factor, cx, cy) {
		cx = cx ?? this.viewport.clientWidth / 2;
		cy = cy ?? this.viewport.clientHeight / 2;
		const k = clamp(this.k * factor, 0.1, 3);
		this.x = cx - (cx - this.x) * k / this.k;
		this.y = cy - (cy - this.y) * k / this.k;
		this.k = k;
		this.apply();
	},

	bind() {
		const el = this.viewport, pointers = new Map();
		let travel = 0, fingers = 0;
		const local = (ev) => {
			const box = el.getBoundingClientRect();
			return [ ev.clientX - box.left, ev.clientY - box.top ];
		};

		el.addEventListener('wheel', (ev) => {
			ev.preventDefault();
			const delta = ev.deltaY * (ev.deltaMode == 1 ? 16 : 1);
			this.zoom(Math.exp(-delta * (ev.ctrlKey ? 0.01 : 0.0015)), ...local(ev));
		}, { passive: false });

		el.addEventListener('pointerdown', (ev) => {
			if (ev.button)
				return;
			if (!pointers.size)
				travel = fingers = 0;
			pointers.set(ev.pointerId, local(ev));
			fingers = Math.max(fingers, pointers.size);
			el.setPointerCapture(ev.pointerId);
		});

		el.addEventListener('pointermove', (ev) => {
			const from = pointers.get(ev.pointerId);
			if (!from)
				return;
			const to = local(ev);
			const other = [ ...pointers ].find(([ id ]) => id != ev.pointerId)?.[1];
			travel += Math.abs(to[0] - from[0]) + Math.abs(to[1] - from[1]);
			pointers.set(ev.pointerId, to);
			/* a layer of its own while it moves, so the animation does not stall */
			el.classList.toggle('tp-dragging', travel > 5);
			if (other) {
				/* pinch: half of this finger's move pans, the distance change zooms */
				const was = Math.hypot(from[0] - other[0], from[1] - other[1]);
				const now = Math.hypot(to[0] - other[0], to[1] - other[1]);
				this.x += (to[0] - from[0]) / 2;
				this.y += (to[1] - from[1]) / 2;
				if (was)
					this.zoom(now / was, (to[0] + other[0]) / 2, (to[1] + other[1]) / 2);
			}
			else {
				this.x += to[0] - from[0];
				this.y += to[1] - from[1];
				this.apply();
			}
		});

		const release = (ev) => {
			const held = pointers.delete(ev.pointerId);
			if (!pointers.size)
				el.classList.remove('tp-dragging');
			if (!held || ev.type != 'pointerup' || fingers > 1 || travel > 5)
				return;
			/* a click, not a drag: the capture hides the real target */
			const target = document.elementFromPoint(ev.clientX, ev.clientY);
			const id = target?.closest('[data-fold]')?.getAttribute('data-fold');
			if (!id)
				return this.details(target?.closest('[data-id]'));
			this.fold.has(id) ? this.fold.delete(id) : this.fold.add(id);
			this.store();
			this.change();
		};
		el.addEventListener('pointerup', release);
		el.addEventListener('pointercancel', release);
		/* the button was let go somewhere that sent no pointerup */
		el.addEventListener('lostpointercapture', release);
	}
});
