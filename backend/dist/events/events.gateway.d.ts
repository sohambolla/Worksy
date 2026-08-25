import { OnGatewayConnection, OnGatewayDisconnect } from '@nestjs/websockets';
import { Server, Socket } from 'socket.io';
export declare class EventsGateway implements OnGatewayConnection, OnGatewayDisconnect {
    server: Server;
    private readonly logger;
    handleConnection(client: Socket): void;
    handleDisconnect(client: Socket): void;
    handleJoinRoom(client: Socket, employeeId: string): {
        status: string;
        room: string;
    };
    notifyAttendanceUpdate(employeeId: string, data: any): void;
    notifyLeaveUpdate(employeeId: string, data: any): void;
    notifyRegularizationUpdate(employeeId: string, data: any): void;
    notifyAnnouncement(data: any): void;
}
