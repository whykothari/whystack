# Prototype

You own the design decision, not the code. The prototype is a throwaway tool. The real build follows [Feature](feature.md).

Speed is more important than polish here. Code quality does not matter, and you make no plan. Put the care into a cheap and correct choice. Propose options that I did not ask for.

1. Name the decision that the prototype makes: which layout, which interaction, or which behavior or timing. No decision means no prototype. Route to Feature.
2. When the design space is open, collect examples. Show me the main themes, colors, and layouts, and let me pick a direction. Skip this when the direction is set.
3. Build it in a scratch folder, apart from the product source. For a visual choice, use plain HTML, CSS, and JavaScript, or the lightest stack that shows the idea. For a behavior or timing choice, write the smallest script that tests it. Use no framework, tests, or abstractions.
4. To compare options, put them behind one switch, such as buttons or a key. Label each option.
5. Verify on the real surface. For a visual choice, take a screenshot of each option and try the interaction. For a behavior choice, log the timing or print the output. The observation is the test.
6. Show the options, the trade-offs, and your recommendation. Give the chosen direction to Feature.

Reply: the options, the evidence (screenshots, or the output or timing), the trade-offs, your recommendation, and the scratch path. Say that the prototype is throwaway.
