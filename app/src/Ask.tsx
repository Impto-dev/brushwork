import { useEffect, useRef } from "react";

export interface Question {
  title: string;
  text: string;
  /** The first one is what Escape does. */
  choices: { label: string; main?: boolean; run?: () => void }[];
}

export function Ask({ question, onClose }: { question: Question; onClose: () => void }) {
  const box = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    if (!box.current?.open) box.current?.showModal();
  }, []);
  return (
    <dialog ref={box} aria-labelledby="ask" onCancel={() => (onClose(), question.choices[0]?.run?.())}>
      <h2 id="ask">{question.title}</h2>
      <p>{question.text}</p>
      <div className="buttons">
        {question.choices.map((c) => (
          <button
            key={c.label}
            className={c.main ? "primary" : ""}
            autoFocus={c.main}
            onClick={() => {
              onClose();
              c.run?.();
            }}
          >
            {c.label}
          </button>
        ))}
      </div>
    </dialog>
  );
}
