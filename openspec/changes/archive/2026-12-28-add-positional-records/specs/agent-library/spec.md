## MODIFIED Requirements

### Requirement: HTTP types describe one operation on a connection
`HttpMethod` SHALL be the constant union `get | post | put | patch | delete`. `Connection` SHALL be
an abstract record with a required `name:string` and an optional `description:string`.
`HttpConnection` SHALL extend `Connection` with a required `baseUrl:string` and SHALL declare no
field named `auth`. `HttpParam` SHALL be a record with required `name:string` and `value:string`, positional in that
order as `positional-records` defines.
`HttpArguments` SHALL be a record with optional `pathParams:HttpParam+`, `query:HttpParam+` and
`body:object`. `HttpTool` SHALL extend `Tool` with required `connection:HttpConnection`,
`method:HttpMethod` and `path:string`, a required `arguments` typed `<function ... />: HttpArguments`,
the function reference type of `function-reference-type` whose result is `HttpArguments`,
and an optional `maxCallsPerConversation:int`. A function of any parameters SHALL satisfy
`arguments` when it returns `HttpArguments`, and a function of another result SHALL NOT. NX SHALL
NOT validate `baseUrl`, `path` or the
relationship between a path's placeholders and the arguments; those are host checks.

#### Scenario: A read tool with a path parameter
- **WHEN** a program that imports `@nx/agent` contains `let shop = <HttpConnection name="shop" baseUrl="https://api.example.com" />` and `let lookupOrder(orderId:string): HttpArguments = <HttpArguments pathParams={ <HttpParam name="orderId" value={orderId} /> } />` and `let orderTool = <HttpTool connection={shop} method={HttpMethod.get} path="/orders/{orderId}" arguments={lookupOrder} />`
- **THEN** analysis SHALL accept the program
- **AND** calling `lookupOrder` through an IR runtime with `orderId` `A17` SHALL return an `HttpArguments` record whose `pathParams` holds one `HttpParam` with `name` `orderId` and `value` `A17`

#### Scenario: A body holds a record the program declares
- **WHEN** a program declares `type NewTicket = { subject:string priority:int }` and `let openTicket(subject:string): HttpArguments = <HttpArguments body={ <NewTicket subject={subject} priority=2 /> } />`
- **THEN** analysis SHALL accept the function
- **AND** calling it through an IR runtime SHALL return an `HttpArguments` record whose `body` is the `NewTicket` record

#### Scenario: Arguments with no body need no type argument
- **WHEN** a program contains `<HttpArguments query={ <HttpParam name="q" value="x" /> } />`
- **THEN** analysis SHALL accept the element with no type argument written

#### Scenario: An arguments function must return HttpArguments
- **WHEN** a program contains `let findPlans(teamSize:int): string* = { "Team" }` and `<HttpTool connection={shop} method={HttpMethod.get} path="/plans" arguments={findPlans} />`
- **THEN** analysis SHALL reject the `arguments` property as a result mismatch, naming the result `string*` and the expected result `HttpArguments`

#### Scenario: An unknown method is rejected
- **WHEN** a program contains `<HttpTool connection={shop} method={HttpMethod.head} path="/" arguments={lookupOrder} />`
- **THEN** analysis SHALL reject `HttpMethod.head` as not a case of `HttpMethod`

#### Scenario: A connection has no credentials field
- **WHEN** a program contains `<HttpConnection name="shop" baseUrl="https://api.example.com" auth="token" />`
- **THEN** analysis SHALL reject `auth` as an unknown property of `HttpConnection`

#### Scenario: Parameters by position
- **WHEN** a program contains `<HttpArguments query={("q", text) ("limit", "10")} />` with `text:string`
- **THEN** `query` SHALL hold two `HttpParam` records with those names and values
