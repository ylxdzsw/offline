(function (root) {
    'use strict'

    const wasm = root.OfflineGames?.wasm || require('../../app/wasm.js')
    const id = 'chinesecheckers'
    if (typeof module === 'object' && module.exports && !wasm.has(id)) {
        const fs = require('node:fs'), path = require('node:path')
        wasm.installBytes(id, fs.readFileSync(path.join(__dirname, '../target/wasm32-unknown-unknown/release/offline_chinesecheckers.wasm')))
    }

    const call = (op, data) => wasm.dispatch(id, {op, ...data})
    const api = {
        EMPTY: 0, HUMAN: 1, AI: 2, sizes: ['small', 'standard'],
        geometry: size => call('geometry', {size}),
        initialBoard: size => call('initialBoard', {size}),
        legalMoves: (board, side) => call('legalMoves', {board, side}),
        applyMove: (board, side, {from, to}) => call('applyMove', {board, side, move: {from, to}}),
        positionKey: (board, side) => call('positionKey', {board, side}),
        status: (board, turn, repetitions = 1) => call('status', {board, turn, repetitions}),
    }
    root.OfflineGames = Object.assign(root.OfflineGames || {}, {ChineseCheckers: api})
    if (typeof module === 'object' && module.exports) module.exports = api
})(globalThis)
