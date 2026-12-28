# Copr runs this target as root, with network, in a clean Fedora: it makes the source package of the newest release (the
# highest v* tag). The build after it has no network, so the source carries the Rust crates.
# build.yml's copr job starts it once it has tagged a version; no commit does.
SHELL := /bin/bash
.SHELLFLAGS := -eo pipefail -c
.ONESHELL:

srpm:
	dnf -y install --setopt=install_weak_deps=False git-core cargo rpm-build
	# rpm and sort -V put 1.0~alpha before 1.0; with a dash it would come after
	ver=$$(git tag -l 'v[0-9]*' | sed 's/^v//; s/-/~/' | sort -V | tail -1)
	[[ -n $$ver ]]
	tag=$${ver/\~/-}
	src=re-la-$$tag
	top=$$(mktemp -d)
	git archive --prefix="$$src/" "v$$tag" | tar x -C "$$top"
	mkdir -p "$$top/$$src/.cargo"
	(cd "$$top/$$src" && cargo vendor --locked > ../config.toml)
	mv "$$top/config.toml" "$$top/$$src/.cargo/config.toml"
	tar czf "$$top/$$src.tar.gz" -C "$$top" "$$src"
	sed "s/^Version:.*/Version:        $$ver/" "$(spec)" > "$$top/re-la.spec"
	date=$$(LC_ALL=C date -ud "@$$(git log -1 --format=%ct "v$$tag")" '+%a %b %d %Y')
	printf '%s\n' "* $$date coffeeicus <coffeelover@coffeelover.uk> - $$ver-1" "- Update to $$ver" >> "$$top/re-la.spec"
	rpmbuild -bs "$$top/re-la.spec" --define "_sourcedir $$top" --define "_srcrpmdir $(outdir)"
