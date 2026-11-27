const test = require('node:test')
const assert = require('node:assert/strict')
const {initialBoard, geometry, legalMoves, applyMove, status, positionKey, HUMAN, AI} = require('./api.js')
const {search} = require('./worker.js')

const smallPosition = (yours, theirs) => {
    const board = Array(73).fill(0)
    for (const index of yours) board[index] = HUMAN
    for (const index of theirs) board[index] = AI
    return board
}

test('both star boards have the correct camps and Standard is the default', () => {
    assert.equal(initialBoard().length, 121)
    for (const [size, holes, pieces] of [['small', 73, 6], ['standard', 121, 10]]) {
        const board = initialBoard(size)
        const spec = geometry(size)
        assert.equal(spec.points.length, holes)
        assert.equal(spec.pieces, pieces)
        assert.equal(board.length, holes)
        assert(board.slice(0, pieces).every(cell => cell === HUMAN))
        assert(board.slice(-pieces).every(cell => cell === AI))
        assert(board.slice(pieces, -pieces).every(cell => cell === 0))
    }
})

test('a symmetric jump can chain, can stop early, and does not capture', () => {
    const board = smallPosition([0, 65, 66, 70, 71, 72], [3, 27, 42, 43, 44, 45])
    const fromTip = legalMoves(board, HUMAN).filter(move => move.from === 0)
    assert.deepEqual(fromTip.find(move => move.to === 18)?.path, [18])
    const chain = fromTip.find(move => move.to === 35)
    assert.deepEqual(chain?.path, [18, 35])
    const next = applyMove(board, HUMAN, chain)
    assert.equal(next[0], 0)
    assert.equal(next[35], HUMAN)
    assert.equal(next[3], AI)
    assert.equal(next[27], AI)
    for (const to of [0, 3, 9]) assert.throws(() => applyMove(board, HUMAN, {from: 0, to}), /illegal move/)
    assert.throws(() => applyMove(board, AI, chain), /illegal move/)

    const obstructed = smallPosition([0, 65, 66, 70, 71, 72], [3, 9, 27, 42, 43, 45])
    assert(!legalMoves(obstructed, HUMAN).some(move => move.from === 0 && move.to === 18))
})

test('the whole opposite camp must be filled by one side, and goal beats repetition', () => {
    const near = smallPosition([60, 68, 69, 70, 71, 72], [25, 26, 27, 28, 29, 30])
    const won = applyMove(near, HUMAN, {from: 60, to: 67})
    assert.deepEqual(status(won, AI, 3), {ended: true, winner: HUMAN, reason: 'goal'})
    const blockedGoal = smallPosition([60, 68, 69, 70, 71, 72], [25, 26, 27, 28, 29, 67])
    assert.equal(status(blockedGoal, HUMAN).ended, false)
    assert.deepEqual(status(near, HUMAN, 3), {ended: true, winner: null, reason: 'repetition'})
    assert.notEqual(positionKey(near, HUMAN), positionKey(near, AI))
    assert.equal(search(won, AI, 'easy').move, null)
    assert.deepEqual(search(near, HUMAN, 'easy').move, {from: 60, to: 67, path: [67]})
})

test('search is reproducible within a fixed node budget and considers prior positions', () => {
    const board = initialBoard()
    const options = {seed: 23, nodeBudget: 5_000, timeBudget: 0, rootBand: 0}
    const first = search(board, HUMAN, 'medium', options)
    assert.deepEqual(first, search(board, HUMAN, 'medium', options))
    assert(legalMoves(board, HUMAN).some(({from, to}) => first.move.from === from && first.move.to === to))
    assert(first.nodes > 0 && first.nodes <= options.nodeBudget)

    const prior = {board: applyMove(board, HUMAN, first.move), side: AI}
    const avoid = search(board, HUMAN, 'easy', {...options, maxDepth: 1, positions: [prior, prior]})
    assert.notDeepEqual(avoid.move, first.move)
    const current = {board, side: HUMAN}
    assert.equal(search(board, HUMAN, 'easy', {...options, positions: [current, current]}).move, null)
})
