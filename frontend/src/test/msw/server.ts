import { setupServer } from "msw/node";

import { refuseTimestampOnDate } from "./date-params";
import { handlers } from "./handlers";

export const server = setupServer(refuseTimestampOnDate, ...handlers);

const addHandlers = server.use.bind(server);
server.use = (...added) => addHandlers(refuseTimestampOnDate, ...added);
