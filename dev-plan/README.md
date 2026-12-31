# Photo Mapper development plan

Status: proposed product and technical specification, 2026-12-02. No implementation is approved. Owner decision (2026-12-02): zero additional expenditure is mandatory.

## Goal

A desktop application for organizing geographically tagged photographs, viewing CAD drawing overlays and printing selected map areas or saving them as PDFs. The application is local-first, suitable for private collections, and intended for internal use rather than requiring a public service or account. It should remain useful when no map service is available.

## Documents

- [Product requirements](01-product-requirements.md): scope and measurable behaviors.
- [Existing software and architecture](02-architecture-and-research.md): alternatives, libraries and technical design.
- [Map providers and privacy](03-maps-and-privacy.md): data flows, provider limitations, network boundaries and offline options.
- [UI and UX specification](04-ui-ux.md): Scribe-derived visual and interaction rules, map clusters, previews and list view.
- [Photo library and data model](05-library-and-data.md): import, export, metadata, local storage and portability.
- [Delivery and acceptance](06-delivery-and-acceptance.md): phases, verification, packaging and development controls.
- [Repository publication controls](../docs/repository-controls.md): standalone pre-push checks, optional privacy configuration, required CI jobs and the restricted local-Git publication path.
- [Decisions for approval](07-decisions-for-approval.md): proposals and optional features, not authorization to implement them.
- [CAD drawing overlays](08-cad-overlays.md): Read-only drawing geometry, DXF/LandXML and other local import formats, coordinate systems.
- [Map print and PDF](09-map-print-and-pdf.md): extents, layout, composition and provider rights.
- [CAD feasibility trial](10-cad-feasibility-trial.md): measured Linux results, exact synthetic test scripts, limitations and follow-up gates.
- [CRS and map-print proof](11-crs-and-print-proof.md): measured follow-up tests, remaining gates and platform-agent instructions.
- [After V1](13-after-v1.md): decided or wanted work that is not in V1.

## Requirement ownership

The requested capabilities are the product baseline: local desktop use, multiple map sources and layers, GPS plotting, thumbnail clustering, click previews, a filterable photo list, batch import/export, projects, read-only CAD/interchange-file overlays (direct DWG/DGN desirable, not mandatory), map print/PDF, a persistent right-hand photo list with All photos and In current view modes, and no unrelated telemetry. Scribe's design guide informs the UI. Cross-platform and portable operation are goals, subject to packaged-app verification.

Recommended choices, pending approval: Electron with TypeScript and React; SQLite; MapLibre GL JS; offline-first maps with eligible no-cost online providers; referenced originals by default with optional managed storage. Owner clarified 2026-12-02 that AutoCAD/Civil 3D are the principal drawing sources, coordinate systems are frequently unidentified and international projects must work; printable satellite imagery is highly desirable. The CAD requirement is read-only overlay geometry, not CAD authoring or preservation of proprietary civil objects. Prioritize zero-cost DXF and LandXML imports, with GeoPackage as open spatial interchange; direct DWG/DGN where feasible. Existing authoring software can export a compatible file locally. No custom Autodesk companion is required for initial delivery. No expenditure, external data transfer or optional feature is authorized by these recommendations.

The repository now contains product and delivery documents, synthetic feasibility scripts and repository publication controls; it still has no application implementation approval. The feasibility harness is exploratory evidence, not a production test suite. Write and review narrower implementation plans after the owner approves the relevant decisions and the project has a verified starting point.

## References

- [Scribe design guide](https://github.com/raisinbran/scrb/blob/main/docs/design/scribe-design-guide.md) and [theme tokens](https://github.com/raisinbran/scrb/blob/main/apps/desktop/src/ui/theme/tokens.css).
- [Development environment standards](https://github.com/henrico813/personal-dev-env/tree/main), especially [shared workflow defaults](https://github.com/henrico813/personal-dev-env/blob/main/ai/AGENTS.md).
- See the research and privacy documents for provider and library sources.

Keep photographs, thumbnails, CAD drawings, derived geometry, map exports, location data, private paths and credentials out of the repository, issue tracker and CI artifacts. All development examples must be fabricated or explicitly authorized non-confidential fixtures.

## Mandatory cost constraint

Zero additional monetary expenditure throughout development, deployment and operation (R18, D13). Use existing hardware and authorized existing software entitlements without incremental fees, or legitimately no-cost dependencies and data. No new license, subscription, SDK purchase, paid upgrade, paid imagery, hosting, paid build/signing service, contractor, billable API or overage. Free tiers must permit ongoing internal use and be incapable of incurring charges; no trial conversion or paid fallback. If a required capability cannot be provided lawfully at zero additional cost, report the gap and evaluate free alternatives rather than procuring a replacement. Engineering-hour estimates are effort, not spending authorization.
