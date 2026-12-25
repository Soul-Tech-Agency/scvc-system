import { Fragment } from "react";

import { argumentNames, type Call } from "../../lib/formula-text/functions";

export function FunctionHint({ call: { info, argument } }: { call: Call }) {
  return (
    <div className="mt-1 flex flex-col text-sm">
      <p className="wrap-anywhere">
        {info.name}(
        {argumentNames(info).map((name, index) => (
          <Fragment key={name}>
            {index > 0 ? ";" : null}
            {index === argument ? <strong className="font-semibold underline">{name}</strong> : name}
          </Fragment>
        ))}
        )
      </p>
      <p className="text-muted-foreground">{info.help}</p>
    </div>
  );
}
