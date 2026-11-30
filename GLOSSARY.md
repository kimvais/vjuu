# Glossary

- **Review**: what the user leaves in the vjuu window: line comments, an overall comment and picks.
- **Verdict**: how the review ended: approved, redo or discard. The first line of the review text.
- **Pick**: the option the user chose in a `choice` block, by its label.
- **Review text**: the markdown vjuu prints and saves. The only format agents, hooks and `vjuu last` read;
  `review.rs` writes it and reads it back.
- **Outcome**: the review text read back: the verdict, the picks and whether it has comments.
