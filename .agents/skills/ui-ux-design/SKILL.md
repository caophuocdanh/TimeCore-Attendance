---
name: ui-ux-design
description: Designs or improves polished, usable, responsive interfaces and design systems. Use for frontend, mobile UI, visual refreshes, component design, layout, typography, accessibility, or design critique.
---

# UI/UX Design

## Start with the product
- Identify primary user, main task, platform, content hierarchy, and success state.
- Inspect the current interface, design tokens, components, and conventions before proposing a new visual language.
- If references or screenshots exist, extract their useful patterns; do not copy blindly.

## Design direction
- Choose one coherent visual concept and explain it briefly before implementation when the work is substantial.
- Establish a deliberate type scale, spacing scale, color roles, surface/elevation rules, radii, and interaction states.
- Use hierarchy, whitespace, alignment, and contrast to guide attention. Avoid decoration without purpose.
- Avoid generic AI-looking UI: arbitrary gradients, excessive glass effects, random icon cards, over-rounded everything, and inconsistent spacing.
- Use a restrained palette. Meet readable contrast and do not communicate status with color alone.
- Prefer existing project components and tokens; add reusable components only when they reduce real duplication.

## Interaction and responsive behavior
- Design for real content, not only ideal demo data.
- Include loading, empty, error, success, disabled, focus, hover, and pressed states as relevant.
- Support keyboard navigation, visible focus, semantic controls, labels, and accessible names.
- Check narrow and wide layouts; prevent overflow, clipped text, and awkward wrapping.
- Respect reduced-motion preferences and platform conventions.

## Implementation loop
1. Build the structure and hierarchy.
2. Apply tokens and component styling consistently.
3. Implement meaningful interactions and states.
4. Run the app and inspect screenshots/browser output when tools are available.
5. Fix visible defects; do not claim visual verification if no visual inspection occurred.

## Deliverable
Summarize the design decisions, changed components, responsive/accessibility considerations, and what was visually verified. Keep the explanation brief.
