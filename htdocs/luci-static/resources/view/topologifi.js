'use strict';
'require view';
'require rpc';

/* Display only: the router sends a finished SVG, this page moves and zooms it.
   It asks for a new one every few seconds while the tab is visible. */

const callRender = rpc.declare({ object: 'topologifi', method: 'render', params: [ 'fold', 'show' ], reject: true });
const callAlias = rpc.declare({ object: 'topologifi', method: 'alias', params: [ 'mac', 'name', 'icon', 'parent' ], reject: true });

const callKnown = rpc.declare({ object: 'topologifi', method: 'known', params: [ 'macs' ], reject: true });

const INTERVAL = 5000;
/* traffic needs two readings: ask for the second one sooner */
const SOON = 2200;
/* the dots move 25 times a second, not at the full rate of the screen: a third of the work for the browser */
const FRAME = 40;
const KEY = 'luci-app-topologifi';
const DEFAULTS = [ 'signal', 'vpn', 'new' ];
const KINDS = [ 'computer', 'laptop', 'phone', 'iphone', 'tablet', 'reader', 'screen', 'server', 'camera', 'indoorcam', 'plug', 'speaker', 'watch', 'console', 'streamer', 'printer', 'router', 'switch', 'device', 'bulb', 'thermostat', 'vacuum', 'hub', 'ap', 'appliance', 'fridge', 'lock', 'sensor', 'board', 'deskphone', 'landline' ];
/* the picklist reads in alphabetical order of what the owner sees */
const KIND_NAMES = { ap: 'access point', appliance: 'home appliance', board: 'single-board computer (Raspberry Pi)', bulb: 'light bulb', camera: 'camera (outdoor)', console: 'game console', deskphone: 'desk phone (VoIP)', fridge: 'fridge', hub: 'smart-home hub', indoorcam: 'camera (indoor)', landline: 'desk phone (classic)', lock: 'smart lock', sensor: 'sensor', thermostat: 'thermostat', vacuum: 'robot vacuum', iphone: 'iPhone', plug: 'smart plug', reader: 'e-reader', screen: 'TV or screen', streamer: 'TV box (Apple TV)' };
const kindName = (k) => KIND_NAMES[k] || k;
/* an option whose label is always text: device names are not trusted as HTML */
const optionOf = (value, label) => Object.assign(text('option', label), { value });
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

/* icons: Lucide, ISC licence, see NOTICE */
const ICONS = {
	hide: '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/><path d="m16 15-3-3 3-3"/>',
	show: '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/><path d="m14 9 3 3-3 3"/>',
	find: '<path d="m21 21-4.34-4.34"/><circle cx="11" cy="11" r="8"/>',
	refresh: '<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>',
	router: '<line x1="2" x2="5" y1="12" y2="12"/><line x1="19" x2="22" y1="12" y2="12"/><line x1="12" x2="12" y1="2" y2="5"/><line x1="12" x2="12" y1="19" y2="22"/><circle cx="12" cy="12" r="7"/><circle cx="12" cy="12" r="3"/>',
	all: '<path d="M3 7V5a2 2 0 0 1 2-2h2"/><path d="M17 3h2a2 2 0 0 1 2 2v2"/><path d="M21 17v2a2 2 0 0 1-2 2h-2"/><path d="M7 21H5a2 2 0 0 1-2-2v-2"/>',
	closer: '<path d="M5 12h14"/><path d="M12 5v14"/>',
	farther: '<path d="M5 12h14"/>',
	download: '<path d="M12 15V3"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/>',
	full: '<path d="m15 15 6 6"/><path d="m15 9 6-6"/><path d="M21 16v5h-5"/><path d="M21 8V3h-5"/><path d="M3 16v5h5"/><path d="m3 21 6-6"/><path d="M3 8V3h5"/><path d="M9 9 3 3"/>',
	small: '<path d="m15 15 6 6m-6-6v4.8m0-4.8h4.8"/><path d="M9 19.8V15m0 0H4.2M9 15l-6 6"/><path d="M15 4.2V9m0 0h4.8M15 9l6-6"/><path d="M9 4.2V9m0 0H4.2M9 9 3 3"/>',
	right: '<path d="M5 12h14"/><path d="m12 5 7 7-7 7"/>',
	down: '<path d="M12 5v14"/><path d="m19 12-7 7-7-7"/>',
	pause: '<rect x="14" y="3" width="5" height="18" rx="1"/><rect x="5" y="3" width="5" height="18" rx="1"/>',
	play: '<path d="M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z"/>',
	chevron: '<path d="m6 9 6 6 6-6"/>',
	reset: '<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/>'
};
const icon = (name, size = 16) => {
	const span = document.createElement('span');
	span.className = 'tp-i';
	span.innerHTML = '<svg viewBox="0 0 24 24" width="' + size + '" height="' + size + '" fill="none" stroke="currentColor" stroke-width="1.75" ' +
		'stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + ICONS[name] + '</svg>';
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
		this.moving = !!saved.moving;
		/* asked for less motion: the dots stand still (the picture is drawn without them) */
		this.calm = window.matchMedia('(prefers-reduced-motion: reduce)');
		/* the layout stays, so the view keeps its place; Safari before 14 knows only addListener */
		const calmer = () => {
			if (this.motion)
				this.motion.hidden = !this.calm.matches;
			this.change();
		};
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
		this.status = E('span', { 'class': 'tp-pill', 'role': 'status' }, _('Loading…'));
		this.alert = E('div', { 'class': 'tp-alert', 'role': 'alert', 'hidden': '' });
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
		const group = (title, content, cls) => E('details', { 'open': wide ? '' : null, 'class': cls || '' }, [ E('summary', {}, [ E('span', {}, title), icon('chevron') ]), ...content ]);
		const button = (label, title, fn, cls) => E('button', { 'type': 'button', 'class': 'tp-btn ' + (cls || ''), 'title': title, 'click': fn }, label);
		/* a toolbar button says what it does; on a phone only the icon is left */
		const tool = (name, label, fn) => button([ icon(name), E('span', { 'class': 'tp-t' }, label) ], label, fn);
		/* an icon alone is named for those who cannot see it */
		const bare = (name, label, fn) => {
			const b = button(icon(name), label, fn);
			b.setAttribute('aria-label', label);
			return b;
		};
		/* two buttons of which one is pressed */
		const choice = (labels, current, pick, name) => {
			const press = (on) => buttons.forEach((b, j) => {
				b.classList.toggle('tp-on', j == on);
				b.setAttribute('aria-pressed', j == on);
			});
			const buttons = labels.map(([ label, title ], i) => {
				const b = button(label, title, () => {
					if (b.classList.contains('tp-on'))
						return;
					press(i);
					pick(i == 1);
					this.store();
				});
				if (typeof label != 'string')
					b.setAttribute('aria-label', title);
				return b;
			});
			press(current ? 1 : 0);
			return E('div', Object.assign({ 'class': 'tp-seg', 'role': 'group' }, name ? { 'aria-label': name } : {}), buttons);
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
		}, 'tp-chip');
		this.mine.hidden = true;

		/* only for a system that asks for less motion: the dots may move all the same.
		   The label tells the state, the icon what a press does. */
		this.motion = button('', '', () => {
			this.moving = !this.moving;
			this.store();
			this.stir();
			this.change();
		}, 'tp-motion');
		this.stir = () => {
			const label = this.moving ? _('Animated') : _('Paused');
			const title = this.moving ? _('The dots move although the system asks for less motion') : _('The dots stand still, as the system asks');
			this.motion.replaceChildren(...(this.moving ? [ E('span', { 'class': 'tp-live' }) ] : []), icon(this.moving ? 'pause' : 'play'), E('span', {}, label));
			this.motion.title = title;
			this.motion.setAttribute('aria-pressed', this.moving);
		};
		this.stir();

		const panel = E('div', { 'class': 'tp-panel' }, [
			choice([ [ _('Topology'), '' ], [ _('Infrastructure'), '' ] ], this.infra, (infra) => {
				this.infra = infra;
				this.data = null;
				this.mode();
				this.change();
			}, _('View')),
			E('div', { 'class': 'tp-pair' }, [
				/* a screen that is wide but not tall suits a map that grows downwards */
				choice([ [ icon('right'), _('The map grows to the right') ], [ icon('down'), _('The map grows downwards') ] ], this.down, (down) => {
					this.down = down;
					this.data = null;
					this.change();
				}, _('Map direction')),
				this.motion
			]),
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
			this.clearer = button([ icon('reset', 14), E('span', {}, _('Clear filters')) ], _('Back to the filters you start with'), clear, 'tp-ghost tp-foot')
		]);
		this.tint();

		this.query = E('input', { 'type': 'search', 'placeholder': _('Name, IP or MAC'), 'input': () => this.search(), 'keydown': (ev) => {
			if (ev.key == 'Enter') {
				ev.preventDefault();
				this.go(this.at + (ev.shiftKey ? -1 : 1));
			}
			else if (ev.key == 'Escape') {
				ev.stopPropagation();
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
				this.download(kind).catch((e) => this.say(_('Not saved: %s').format(e.message), true));
			})));
		this.sidebar = tool('hide', _('Hide filters'), () => {
			this.collapsed = !this.collapsed;
			this.store();
			this.mode();
		});

		this.expand = bare('full', _('Full screen'), () => this.full(!this.layout.classList.contains('tp-full')));
		/* Esc and the browser's own button leave full screen too */
		document.addEventListener('fullscreenchange', () => {
			if (!document.fullscreenElement && this.layout.classList.contains('tp-full'))
				this.full(false);
		});
		document.addEventListener('keydown', (ev) => {
			if (ev.key == 'Escape' && !this.card.hidden)
				return this.details(null);
			if (ev.key == 'Escape' && ev.target.tagName != 'INPUT' && !document.fullscreenElement && this.layout.classList.contains('tp-full'))
				this.full(false);
		});

		this.motion.hidden = !this.calm.matches;
		this.layout = E('div', { 'class': 'tp-layout' }, [
			panel,
			E('div', { 'class': 'tp-frame' }, [
				/* three groups: the filters and search, the view, the data */
				E('div', { 'class': 'tp-tools' }, [
					E('div', { 'class': 'tp-group' }, [
						this.sidebar,
						E('span', { 'class': 'tp-drop' }, [ tool('find', _('Find'), () => finding(find.hidden)), find ])
					]),
					E('div', { 'class': 'tp-bar', 'role': 'group', 'aria-label': _('View') }, [
						E('span', { 'class': 'tp-cluster' }, [
							bare('router', _('Go to router'), () => this.center()),
							bare('all', _('Whole map'), () => this.fit(0.1))
						]),
						E('span', { 'class': 'tp-cluster' }, [
							bare('farther', _('Zoom out'), () => this.zoom(0.8)),
							bare('closer', _('Zoom in'), () => this.zoom(1.25))
						]),
						E('span', { 'class': 'tp-cluster' }, [ this.expand ])
					]),
					E('div', { 'class': 'tp-group' }, [
						tool('refresh', _('Refresh'), () => this.refresh()),
						E('span', { 'class': 'tp-drop tp-end' }, [ tool('download', _('Download'), () => formats.hidden = !formats.hidden), formats ])
					])
				]),
				E('div', { 'class': 'tp-stage' }, [ this.viewport, this.card, this.alert ])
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
		setInterval(() => {
			if (this.animated && !document.hidden)
				this.canvas.firstElementChild.setCurrentTime(performance.now() / 1000);
		}, FRAME);
		requestAnimationFrame(() => this.refresh());
		this.sheet = E('link', { 'rel': 'stylesheet', 'href': L.resource('topologifi/topologifi.css') });
		this.page = E('div', { 'class': 'tp-page' }, [
			this.sheet,
			E('div', { 'class': 'tp-head' }, [
				E('h2', {}, [ E('img', { 'class': 'tp-logo', 'src': L.resource('topologifi/icon.svg'), 'alt': '' }), _('Topology') ]),
				this.status
			]),
			this.layout
		]);
		return this.page;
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
		this.expand.replaceChildren(icon(on ? 'small' : 'full'));
		this.expand.setAttribute('aria-label', label);
		if (on)
			this.layout.requestFullscreen?.().catch(() => {});
		else if (document.fullscreenElement == this.layout)
			document.exitFullscreen();
	},

	store() {
		try {
			localStorage.setItem(KEY, JSON.stringify({ v: 2, show: [ ...this.show ], fold: [ ...this.fold ],
				infra: this.infra, down: this.down, moving: this.moving, collapsed: this.collapsed }));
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
			if (!/^(c-|peer-|sw-|gateway$)/.test(node.getAttribute('data-id')))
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
		svg.querySelectorAll('*').forEach((e) => [ 'data-id', 'data-key', 'data-fold', 'data-name', 'data-kind', 'data-parent', 'data-ap', 'data-new' ].forEach((a) => e.removeAttribute(a)));
		/* so does the label of a device that has no other name */
		svg.querySelectorAll('text').forEach((t) =>
			t.textContent = t.textContent.replace(/\b[0-9a-f]{2}([:-][0-9a-f]{2}){5}\b/gi, _('unnamed device')));
		/* the picture viewers of Linux desktops do not draw a dot of no length */
		svg.querySelectorAll('[stroke-dasharray]').forEach((e) =>
			e.setAttribute('stroke-dasharray', e.getAttribute('stroke-dasharray').replace(/(^| )0(?= )/g, '$1.01')));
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
		}).catch((e) => this.say(_('Not saved: %s').format(e.message), true));
	},

	/* light text means a dark theme; checked each time, themes switch live */
	backdrop() {
		const color = getComputedStyle(this.layout).color;
		if (color === this.lastColor)
			return;
		this.lastColor = color;
		this.probe = this.probe || document.createElement('canvas').getContext('2d', { willReadFrequently: true });
		this.probe.fillStyle = color;
		this.probe.fillRect(0, 0, 1, 1);
		const [ r, g, b ] = this.probe.getImageData(0, 0, 1, 1).data;
		this.page.classList.toggle('tp-dark', r * 299 + g * 587 + b * 114 > 128000);
	},

	/* what to ask for, which is also the name of the answer */
	/* the line beside the title; an error also shows over the map, because a full screen hides the title */
	say(text, bad) {
		if (this.status.textContent != text)
			this.status.textContent = text;
		this.status.classList.toggle('tp-bad', !!bad);
		this.alert.textContent = bad ? text : '';
		this.alert.hidden = !bad;
	},

	wanted() {
		const show = [ ...this.show, ...(this.infra ? [ 'infra' ] : []), ...(this.down ? [ 'down' ] : []), ...(this.calm.matches && !this.moving ? [ 'still' ] : []) ];
		return [ [ ...this.fold ].sort().join(','), show.sort().join(',') ];
	},

	/* the Clear filters button is blue while the filters differ from the ones you start with */
	tint() {
		const changed = this.fold.size > 0 || this.show.size != DEFAULTS.length || DEFAULTS.some((key) => !this.show.has(key));
		this.clearer.classList.toggle('tp-dirty', changed);
	},

	/* a choice seen before is drawn at once, the fresh one follows */
	change() {
		this.tint();
		const known = this.seen.get(String(this.wanted()));
		if (known)
			this.paint(known);
		this.refresh();
	},

	paint(r) {
		this.update(r);
		this.say(_('%d online').format(r.online));
		this.offline.textContent = '%d'.format(r.offline);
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
			this.seen.delete(key);
			if (this.seen.size >= 16)
				this.seen.delete(this.seen.keys().next().value);
			this.seen.set(key, r);
			if (/class="tp-link"[^>]*>measuring…</.test(r.svg))
				wait = SOON;
			/* the choice has changed meanwhile: this answer is already old */
			if (key == String(this.wanted()))
				this.paint(r);
		}).catch((e) => {
			this.say(_('Cannot read the topology: %s').format(e.message), true);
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
		this.animated = r.svg.includes('<animate');
		/* the new dots carry on where the old ones were; the timer moves them */
		this.canvas.firstElementChild.pauseAnimations();
		this.canvas.firstElementChild.setCurrentTime(performance.now() / 1000);
		old ? this.apply() : this.fit(0.6);
		this.matches = this.collect();
		this.mark();
	},

	/* details of a node; for a device also its name and picture */
	details(node) {
		this.card.hidden = !node;
		if (!node) {
			this.opened = null;
			return;
		}
		const opened = this.opened = {};
		const tip = node.querySelector('title')?.textContent;
		const lines = tip ? tip.split('\n') : [ ...node.querySelectorAll('text') ].map((t) => t.textContent);
		const close = E('button', { 'type': 'button', 'class': 'btn cbi-button tp-close', 'click': () => this.details(null) }, '×');
		this.card.replaceChildren(close, ...lines.filter((l) => l).map((l, i) => text('div', l, i ? '' : 'tp-title')));

		const id = node.getAttribute('data-id');
		const keyOf = (g) => g.getAttribute('data-key') || g.getAttribute('data-id')?.match(/^(?:c|peer)-([0-9a-f]{12})$/)?.[1] || null;
		const own = keyOf(node);
		if (!own)
			return;
		const name = E('input', { 'type': 'text', 'maxlength': 40, 'placeholder': _('Automatic name') });
		name.value = node.getAttribute('data-name') || '';
		const kind = E('select', {}, [ E('option', { 'value': '' }, _('Automatic picture')), ...KINDS.map((k) => [ k, kindName(k) ]).sort((a, b) => a[1].toLowerCase().localeCompare(b[1].toLowerCase())).map(([ k, label ]) => E('option', { 'value': k }, label)) ]);
		kind.value = node.getAttribute('data-kind') || '';
		/* which access point a device is on: the router cannot tell, the owner can */
		const labelOf = (g) => {
			const custom = g.getAttribute('data-name');
			if (custom)
				return custom;
			const base = g.querySelector('title')?.textContent.split('\n')[0]
				|| [ ...g.querySelectorAll('.tp-label') ].map((t) => t.textContent).join(' ');
			const swPort = g.getAttribute('data-id')?.match(/^sw-(.+)$/)?.[1];
			return swPort ? `${base} (${swPort})` : base;
		};
		const aps = id.startsWith('c-') ? [ ...this.canvas.querySelectorAll('[data-ap]') ]
			.map((g) => [ keyOf(g), labelOf(g) ])
			.filter(([ mac ]) => mac && mac !== own)
			.sort((a, b) => a[1].toLowerCase().localeCompare(b[1].toLowerCase())) : [];
		const parent = E('select', {}, [ E('option', { 'value': '' }, _('Automatic')), ...aps.map(([ mac, label ]) => optionOf(mac, label)) ]);
		const current = node.getAttribute('data-parent') || '';
		/* an access point that is not drawn now (offline) stays chosen, or Save would forget it */
		if (current && !aps.some(([ mac ]) => mac === current))
			parent.append(optionOf(current, _('An access point that is not shown')));
		parent.value = current;
		parent.disabled = !aps.length && !current;
		/* every field says what it is; the access point one also says how to get a choice into it */
		const field = (caption, control, hint) => [ text('div', caption, 'tp-field'), control, ...(hint ? [ text('div', hint, 'tp-hint') ] : []) ];
		const err = text('div', '', 'tp-err');
		err.hidden = true;
		const saveBtn = E('button', { 'type': 'button', 'class': 'btn cbi-button cbi-button-save' }, _('Save'));
		const save = () => {
			if (saveBtn.disabled)
				return;
			saveBtn.disabled = true;
			err.hidden = true;
			callAlias(own, name.value, kind.value, parent.value).then((r) => {
				if (r?.error)
					throw new Error(r.error);
				if (this.opened === opened)
					this.details(null);
				/* the old answers still carry the old name */
				this.seen.clear();
				this.refresh();
			}).catch((e) => {
				saveBtn.disabled = false;
				if (this.opened === opened && !this.card.hidden) {
					err.textContent = _('Not saved: %s').format(e.message);
					err.hidden = false;
				}
				else {
					this.say(_('Not saved: %s').format(e.message), true);
				}
			});
		};
		saveBtn.addEventListener('click', save);
		name.addEventListener('keydown', (ev) => {
			if (ev.key == 'Enter') {
				ev.preventDefault();
				save();
			}
		});
		this.card.append(...field(_('Name'), name), ...field(_('Picture'), kind));
		if (id.startsWith('c-'))
			this.card.append(...field(_('Connected to'), parent, parent.disabled
				? _('No access points yet. To add one: open that access point, set its picture to “Access point” and save. Devices can then be put under it here.')
				: _('The router cannot tell which access point a device uses. Pick it here and the device is drawn under that access point.')));
		this.card.append(err, saveBtn);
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
