## ADDED Requirements

### Requirement: The handler's host context takes host visualizer modules
The factory's host context SHALL accept an optional ordered list of host visualizer modules, each with
a URI and source, included in every query's snapshot with the editor language service's meaning. A
request SHALL NOT be able to supply one, and a request document whose URI or identity equals one's
SHALL be refused as malformed, naming it.

#### Scenario: Visual reading through the handler
- **WHEN** the handler is constructed with a host visualizer module and a `sourceTree` request with `visualizers: {}` arrives
- **THEN** the answer SHALL carry that module's visualizers without the request naming it

#### Scenario: A request cannot shadow a host visualizer module
- **WHEN** a request's documents include one with a host visualizer module's identity
- **THEN** the handler SHALL refuse the request as malformed, naming that identity
