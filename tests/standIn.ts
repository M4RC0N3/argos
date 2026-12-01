// Stand-ins for the few DOM calls a piece's drawing makes: the vitest environment has no DOM.

export interface StandIn {
	tag: string;
	className: string;
	classes: Set<string>;
	style: Record<string, string>;
	children: StandIn[];
	textContent: string;
	listeners: Record<string, ((e: unknown) => unknown)[]>;
	classList: { add(...c: string[]): void; remove(...c: string[]): void; contains(c: string): boolean };
	append(...nodes: StandIn[]): void;
	addEventListener(name: string, f: (e: unknown) => unknown): void;
	ownerDocument: typeof doc;
}

export const doc = {
	/** The listeners a drawing's selection puts on its document. */
	listeners: {} as Record<string, unknown[]>,
	addEventListener(name: string, f: unknown) {
		(doc.listeners[name] ??= []).push(f);
	},
	removeEventListener() {},
	createElement: (tag: string) => element(tag),
	createTextNode: (text: string) => {
		const node = element('#text');
		node.textContent = text;
		return node;
	}
};

export function element(tag: string): StandIn {
	let own = '';
	const node: StandIn = {
		tag,
		classes: new Set(),
		style: {},
		children: [],
		listeners: {},
		get className() {
			return [...node.classes].join(' ');
		},
		set className(v: string) {
			node.classes = new Set(v.split(' ').filter(Boolean));
		},
		get textContent() {
			return own + node.children.map((c) => c.textContent).join('');
		},
		set textContent(v: string) {
			own = v;
			node.children = [];
		},
		classList: {
			add: (...c) => c.forEach((x) => node.classes.add(x)),
			remove: (...c) => c.forEach((x) => node.classes.delete(x)),
			contains: (c) => node.classes.has(c)
		},
		append: (...nodes) => node.children.push(...nodes),
		addEventListener: (name, f) => (node.listeners[name] ??= []).push(f),
		ownerDocument: doc
	};
	return node;
}

/** Every node under `root` with `tag`, in order. */
export function all(root: StandIn, tag: string): StandIn[] {
	return root.children.flatMap((c) => [...(c.tag === tag ? [c] : []), ...all(c, tag)]);
}

/** Every node under `root` with the class `name`, in order. */
export function withClass(root: StandIn, name: string): StandIn[] {
	return root.children.flatMap((c) => [...(c.classes.has(name) ? [c] : []), ...withClass(c, name)]);
}
