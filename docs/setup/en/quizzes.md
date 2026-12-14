# Quizzes on your cards

**Other languages:** [Español](../es/quizzes.md) · [Українська](../uk/quizzes.md) · [Русский](../ru/quizzes.md)

Your AI assistant can write quiz questions onto your cards. These are **author quizzes**: they belong to
the card and, in the app, they replace the automatic quiz of the same type. So instead of random wrong
options, you get questions that are close to the right answer, with hard but fair choices.

## How it works

Three quiz types are supported:

- **Single choice** (2 to 6 options, exactly one correct). Replaces the automatic "pick the meaning".
- **Put in order** (2 to 12 words or chunks, plus up to 4 decoy words). Replaces the automatic "build the phrase".
- **Typed answer** (1 to 5 accepted answers). Replaces the automatic "translate and type".

In the app you answer, tap **Check**, and then the quiz's explanation is shown, so write or ask for one.
A card holds up to 10 quizzes. Cards without author quizzes keep the automatic ones.

**Good to know:**

- The assistant sends a card's quizzes as a whole list. To add one quiz it first reads the card and sends
  the existing quizzes back too, so nothing is lost.
- Quizzes copy the card's front and back. If you change a card's text, ask the assistant to rewrite its quizzes.
- Wrong options never include a second correct answer: a different tense that your language cannot tell
  apart, or a synonym, goes into the accepted answers of a typed answer instead.

## Ready-to-paste prompts

### 1. Add quizzes to an existing deck

In your AI app pick the `add_quizzes` prompt (a `/` menu or a "prompts" button) and give it the catalog
id. Otherwise type:

```text
Use the add_quizzes prompt for my catalog "Spanish for travel" (catalog id <uuid>). Do 10 cards at a
time and show me each batch before you save it.
```

Tools: `list_cards` → `update_card` (or the `add_quizzes` prompt).

### 2. Hard choice quizzes for a language deck

```text
For each card of my "Spanish for travel" deck write a single-choice question that asks the meaning of
the Spanish phrase. Give 3 to 5 wrong options in English that are plausible: same length and register,
each one changing just one thing (a word, the person, a negation, a false friend). Never a second
correct translation. Add a short explanation. Do 10 cards, then wait for my OK.
```

Tools: `list_cards` → `update_card`.

### 3. Put the words in order

```text
For the phrases in my "Spanish for travel" deck add a put-in-order quiz: the Spanish words in the right
order, plus 2 to 4 decoy words learners often confuse with them (for example "hermana" for "hermano").
The instruction should be in English and the English meaning shown in bold. Show me the first 5 cards
before you continue.
```

Tools: `list_cards` → `update_card`.

### 4. Typed answer (translation, gap, verb forms)

```text
Add a typed-answer quiz to every card of my "Spanish verbs" deck. Ask me to translate the English
sentence into Spanish, and list every accepted way to write it (for example the preterite and the
present perfect when both fit). For cards with a verb, also ask for a missing verb form with the
sentence shown in bold and a one-line explanation of the tense.
```

Tools: `list_cards` → `update_card`.

### 5. Only cards without quizzes

```text
In my "Spanish for travel" deck find the cards that have no quizzes yet and write quizzes only for
them: a meaning question with plausible wrong options, a put-in-order quiz and a typed answer. Don't
touch the cards that already have quizzes. At the end tell me how many cards you did and how many you
skipped.
```

Tools: `list_cards` → `update_card`.

### 6. Fix or replace one card's quiz

```text
In my "Spanish for travel" deck, card "¿Dónde está la estación?": the wrong options of its meaning
question are too easy. Read the card, replace that quiz with a harder one (same language and length,
one detail changed in each wrong option) and keep its other quizzes as they are.
```

Tools: `get_card` → `update_card`.

### 7. A new deck with quizzes included

```text
Create an EngrAmo deck "Spanish at the restaurant" with 12 useful phrases (Spanish on the front,
English on the back, dictionary for the key words). Give every card 2 to 3 quizzes: a meaning question
with plausible wrong options, a put-in-order quiz with decoys, and a typed answer. Add an explanation
to each quiz.
```

Tools: `generate_catalog_with_cards` (cards with `quizzes`). To add quizzes to a deck you already have, use prompt 1.

[Back to the setup guides](README.md)
