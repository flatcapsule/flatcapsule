---
tags:
  - explanation
  - flatcapsule
---

# The comparison pipeline

The walker has produced a closure of about fifty host library paths, each with a canonical absolute location on the host filesystem. For each one, the capture phase needs a single answer: capture from the host, or leave the rootfs's copy in place. The answer depends on which side has the newer public ABI.

"Newer public ABI" does not come from a single signal. Linux shared libraries publish their version information through three different mechanisms, and no single mechanism appears in every library. The comparator chain runs three independent comparators in fixed order, each asking a different question about the same pair of files. The first to return a definitive answer wins, while ties pass to the next comparator.

## Three signals, three comparators

**`Versions`: version-definition superset.** ELF symbol versioning gives a library a `DT_VERDEF` table, a list of version names the library exports: `GLIBC_2.34`, `GLIBC_2.35`, `WAYLAND_CLIENT_1_22_0`. A library compiled against glibc 2.39 declares every `GLIBC_2.X` for X up to 39. The same library from glibc 2.36 declares versions up to 36. The superset relation on version-name sets measures directly which library runs newer: if side A declares every version side B does plus more, A wins outright.

This signal carries the most weight because `DT_VERDEF` names make an explicit, machine-readable statement of ABI version from the library's authors. It also covers the fewest libraries: libraries without symbol versioning (`libgallium-25.2.so`, libraries built without `-Wl,--version-script`) have no `DT_VERDEF` table at all. For these, `Versions` abstains.

**`Symbols`: exported-symbol superset.** Every shared library exports a symbol table. Libraries that add functionality over time export more symbols. `Symbols` collects every exported symbol from both sides and canonicalises each as `name@version`, so `printf@GLIBC_2.2.5` and `printf@GLIBC_2.34` stay distinct. It then asks the same superset question: does one side export every symbol the other does, plus more?

This catches libraries that grow monotonically, and most do. It fails when the symbol set shrinks between versions (an ABI-breaking cleanup) or when both sides export the same symbols while one runs newer in ways the symbol table cannot show (bug fixes, performance improvements). For these, `Symbols` abstains.

**`Filename`: filename-version comparison.** The on-disk filename's trailing version digits (`libwayland-client.so.0.22.0` versus `libwayland-client.so.0.21.5`) give a numeric comparison. This signal carries the least weight: filename versioning follows a distro convention rather than an ABI guarantee. A distribution might backport ABI changes into an older version string, or provide a newer version string with no ABI changes at all. It runs after the first two comparators abstain, which means the libraries that reach it count as the small helper libraries (`libfdt.so.1`, `libcap.so.2`) where neither version-definition tables nor symbol-set differences offer a signal.

The chain order (`Versions` first, `Symbols` second, `Filename` third) reflects decreasing reliability. A design that ran `Filename` first would produce wrong answers whenever a library's filename version and ABI version diverged, which happens often in enterprise distributions that backport fixes into older version strings.

## Ties default to host

When all three comparators abstain (both sides have the same version names, the same exported symbols, and the same filename version), the chain returns "prefer host." The reasoning does not rest on the host's quality. The user invoked FlatCapsule to use the host's GPU stack, and a tie means the two libraries work interchangeably. Picking the host costs nothing. Picking the rootfs would surprise users who see an exact-match library on the host get skipped.


## When comparing version names misleads

A library records which version of its interface each function belongs to, using names like `GLIBC_2.34`. Every release that adds functions adds a new name and keeps all the older ones, so the names a copy carries show how far its interface has grown. Comparing two copies of the same library then comes down to comparing their names. The copy that has every name the other does plus more runs newer:

```
libc.so.6, glibc 2.34:   GLIBC_2.31  GLIBC_2.32  GLIBC_2.33  GLIBC_2.34
libc.so.6, glibc 2.31:   GLIBC_2.31
                         the first has every name the second has, and three more → newer
```

This trustworthiness holds as long as a library's names record nothing but its growing interface. For almost every library, that rule works. A pair of libraries carries names that break it, and for them comparing names this way gives the wrong answer in opposite ways.

`libc.so.6` carries a name that records no interface growth at all: `GLIBC_PRIVATE`, which marks the symbols glibc keeps for its own internal use. What lives under that name changes from release to release for reasons that never affect the functions a program calls, so two copies with an identical public interface can still differ there:

```
host libc.so.6:    GLIBC_2.31 … GLIBC_2.34   GLIBC_PRIVATE
rootfs libc.so.6:  GLIBC_2.31 … GLIBC_2.34   GLIBC_PRIVATE
                   public names identical — only the symbols behind GLIBC_PRIVATE differ
```

Let `GLIBC_PRIVATE` count and the comparison judges one of these two equal libraries as newer. The comparison works when the name stays set aside.

`libcrypt.so.1` carries the right kind of names, but spelled two ways depending on the system's age. Its functions used to belong to glibc, where the names began with `GLIBC_`. From glibc 2.39 on they belong to a separate library, libxcrypt, where the names begin with `XCRYPT_`. The same library describes itself in one vocabulary on an older system and another on a newer one:

```
host libcrypt.so.1 (newer):    XCRYPT_2.0  XCRYPT_4.3
rootfs libcrypt.so.1 (older):  GLIBC_2.2.5 … GLIBC_2.27
                               one library, two naming systems
```

Compare within a single vocabulary and the other side looks empty. The comparison works when both vocabularies read as one.

Every other library's names record pure interface history, so comparing them directly already works.

<!-- vale off -->
--8<-- "_glossary.md"
<!-- vale on -->
